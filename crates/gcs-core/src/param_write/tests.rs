use super::*;
use gcs_types::InvalidValue;

const TARGET: (u8, u8) = (1, 1);

fn echo(name: &str, value: f32, t: MavParamType) -> PARAM_VALUE_DATA {
    PARAM_VALUE_DATA {
        param_value: value,
        param_count: 1400,
        param_index: 12,
        param_id: CharArray::from(name),
        param_type: t,
    }
}

fn error(name: &str, e: MavParamError) -> PARAM_ERROR_DATA {
    PARAM_ERROR_DATA {
        param_index: -1,
        target_system: 255,
        target_component: 190,
        param_id: CharArray::from(name),
        error: e,
    }
}

fn start(name: &str, t: ParamType, value: f64, now: Instant) -> Write {
    let (w, first) = Write::start(TARGET, name, t, value, now).expect("valid");
    let MavMessage::PARAM_SET(set) = first else {
        panic!("expected PARAM_SET, got {first:?}");
    };
    assert_eq!(set.param_id.to_str().unwrap(), name);
    assert_eq!((set.target_system, set.target_component), TARGET);
    assert_eq!(f64::from(set.param_value), f64::from(value as f32));
    w
}

#[test]
fn checks_the_value_against_the_type() {
    let now = Instant::now();
    let err = |t, v| Write::start(TARGET, "P", t, v, now).err();
    assert_eq!(
        err(ParamType::Float, f64::NAN),
        Some(ParamError::InvalidValue {
            reason: InvalidValue::NotFinite
        })
    );
    assert_eq!(
        err(ParamType::Int16, 1.5),
        Some(ParamError::InvalidValue {
            reason: InvalidValue::NotInteger
        })
    );
    assert_eq!(
        err(ParamType::Int8, 128.0),
        Some(ParamError::InvalidValue {
            reason: InvalidValue::OutOfTypeRange {
                min: -128.0,
                max: 127.0
            }
        })
    );
    // PARAM_SET carries a float: 16 777 217 would arrive as 16 777 216.
    assert_eq!(
        err(ParamType::Int32, 16_777_217.0),
        Some(ParamError::InvalidValue {
            reason: InvalidValue::NotExact
        })
    );
    assert_eq!(err(ParamType::Int32, 16_777_216.0), None);
    assert_eq!(err(ParamType::Int32, -2_147_483_648.0), None);
    assert_eq!(err(ParamType::Int8, -128.0), None);
    assert_eq!(err(ParamType::Float, 0.135), None);
}

#[test]
fn succeeds_on_the_exact_echo() {
    let now = Instant::now();
    let mut w = start("ATC_RAT_RLL_P", ParamType::Float, 0.15, now);
    assert_eq!(
        w.on_param_value(&echo("ATC_RAT_RLL_D", 0.15, MavParamType::MAV_PARAM_TYPE_REAL32)),
        WriteStep::default(),
        "another name is not ours"
    );
    let step = w.on_param_value(&echo("ATC_RAT_RLL_P", 0.15, MavParamType::MAV_PARAM_TYPE_REAL32));
    assert_eq!(step.done, Some(Ok(0.15)));
}

#[test]
fn reports_the_value_the_vehicle_kept() {
    let now = Instant::now();
    let mut w = start("BATT_CAPACITY", ParamType::Int32, 5200.0, now);
    let step = w.on_param_value(&echo("BATT_CAPACITY", 3300.0, MavParamType::MAV_PARAM_TYPE_INT32));
    assert_eq!(step.done, Some(Err(ParamError::Rejected { value: 3300.0 })));
}

#[test]
fn maps_param_errors() {
    let now = Instant::now();
    let mut w = start("NOPE", ParamType::Float, 1.0, now);
    assert_eq!(
        w.on_param_error(&error("NOPE", MavParamError::MAV_PARAM_ERROR_DOES_NOT_EXIST))
            .done,
        Some(Err(ParamError::UnknownParam))
    );
    let mut w = start("STAT_RUNTIME", ParamType::Int32, 1.0, now);
    assert_eq!(
        w.on_param_error(&error(
            "STAT_RUNTIME",
            MavParamError::MAV_PARAM_ERROR_PERMISSION_DENIED
        ))
        .done,
        Some(Err(ParamError::Denied))
    );
    // Out of range: wait for the PARAM_VALUE that follows with the kept value.
    let mut w = start("P", ParamType::Float, 1.0, now);
    assert_eq!(
        w.on_param_error(&error("P", MavParamError::MAV_PARAM_ERROR_VALUE_OUT_OF_RANGE)),
        WriteStep::default()
    );
}

#[test]
fn sends_again_then_reads_back_then_gives_up() {
    let t0 = Instant::now();
    let mut w = start("P", ParamType::Float, 2.0, t0);
    assert_eq!(w.tick(t0 + WRITE_TIMEOUT / 2), WriteStep::default());
    let mut t = t0;
    for _ in 1..WRITE_TRIES {
        t += WRITE_TIMEOUT;
        let step = w.tick(t);
        assert!(matches!(step.send[..], [MavMessage::PARAM_SET(_)]), "{step:?}");
    }
    t += WRITE_TIMEOUT;
    let step = w.tick(t);
    let [MavMessage::PARAM_REQUEST_READ(read)] = &step.send[..] else {
        panic!("expected a read request, got {step:?}");
    };
    assert_eq!((read.param_index, read.param_id.to_str().unwrap()), (-1, "P"));
    t += WRITE_TIMEOUT;
    assert_eq!(w.tick(t).done, Some(Err(ParamError::NoReply)));
}

#[test]
fn a_read_back_after_a_silent_save_still_succeeds() {
    let t0 = Instant::now();
    let mut w = start("P", ParamType::Int8, 3.0, t0);
    let mut t = t0;
    for _ in 0..WRITE_TRIES {
        t += WRITE_TIMEOUT;
        w.tick(t);
    }
    let step = w.on_param_value(&echo("P", 3.0, MavParamType::MAV_PARAM_TYPE_INT8));
    assert_eq!(step.done, Some(Ok(3.0)));
}
