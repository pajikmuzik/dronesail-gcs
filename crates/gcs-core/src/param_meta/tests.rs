use super::*;

/// A cut-down `apm.pdef.xml` in the shape `xmlemit.py` writes.
const PDEF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!-- Generated from git tag Copter-4.7.1 -->
<paramfile>
  <vehicles>
    <parameters name="ArduCopter">
      <param humanName="Eeprom format version number" name="ArduCopter:FORMAT_VERSION" documentation="Incremented when the format changes" user="Advanced">
</param>
      <param humanName="Throttle stick behavior" name="ArduCopter:PILOT_THR_BHV" documentation="Use &quot;1&quot; for sprung sticks" user="Standard">
        <bitmask>
          <bit code="0">Feedback from mid stick</bit>
          <bit code="2">Disarm on land detection</bit>
        </bitmask>
        <field name="Bitmask">0:Feedback from mid stick,2:Disarm on land detection</field>
      </param>
      <param humanName="RTL Altitude" name="ArduCopter:RTL_ALT" documentation="The minimum alt above home" user="Standard">
        <field name="Units">cm</field>
        <field name="UnitText">centimeters</field>
        <field name="Range">30 300000</field>
        <field name="Increment">1</field>
      </param>
      <param humanName="Frame Class" name="ArduCopter:FRAME_CLASS" documentation="Controls major frame class" user="Standard">
        <values>
          <value code="0">Undefined</value>
          <value code="1">Quad</value>
          <value code="2">Hexa &amp; more</value>
        </values>
        <field name="RebootRequired">True</field>
      </param>
    </parameters>
  </vehicles>
  <libraries>
    <parameters name="STAT_">
      <param humanName="Total runtime" name="STAT_RUNTIME" documentation="Seconds" user="Standard">
        <field name="ReadOnly">True</field>
      </param>
      <param humanName="Duplicate" name="RTL_ALT" documentation="second entry" user="Advanced"/>
    </parameters>
  </libraries>
</paramfile>
"#;

#[test]
fn parses_the_fields_the_ui_uses() {
    let metas = parse_pdef(PDEF).expect("parses");
    let names: Vec<&str> = metas.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "FORMAT_VERSION",
            "PILOT_THR_BHV",
            "RTL_ALT",
            "FRAME_CLASS",
            "STAT_RUNTIME"
        ],
        "vehicle prefix stripped, duplicate dropped"
    );
    let by = |n: &str| metas.iter().find(|m| m.name == n).unwrap();

    let fv = by("FORMAT_VERSION");
    assert!(fv.advanced);
    assert_eq!(fv.display_name, "Eeprom format version number");

    let bhv = by("PILOT_THR_BHV");
    assert_eq!(bhv.description, "Use \"1\" for sprung sticks");
    assert_eq!(
        bhv.bits,
        vec![
            ParamBit {
                bit: 0,
                label: "Feedback from mid stick".into()
            },
            ParamBit {
                bit: 2,
                label: "Disarm on land detection".into()
            },
        ]
    );

    let rtl = by("RTL_ALT");
    assert_eq!(rtl.description, "The minimum alt above home");
    assert_eq!(
        (rtl.units.as_deref(), rtl.unit_text.as_deref()),
        (Some("cm"), Some("centimeters"))
    );
    assert_eq!(
        (rtl.min, rtl.max, rtl.increment),
        (Some(30.0), Some(300000.0), Some(1.0))
    );
    assert!(!rtl.reboot_required);

    let fc = by("FRAME_CLASS");
    assert!(fc.reboot_required);
    assert_eq!(fc.options.len(), 3);
    assert_eq!(fc.options[2].label, "Hexa & more");

    assert!(by("STAT_RUNTIME").read_only);
}

#[test]
fn rejects_files_without_parameters() {
    assert_eq!(parse_pdef("<paramfile/>"), Err(MetaParseError::Empty));
    assert!(matches!(
        parse_pdef("<paramfile><param"),
        Err(MetaParseError::Xml(_))
    ));
}

#[test]
fn finds_the_file_for_a_firmware_version() {
    assert_eq!(version_for_firmware("4.6.2"), "4.6.2");
    assert_eq!(version_for_firmware("4.8.0-dev"), DEV_VERSION);
    assert_eq!(version_for_firmware("4.7.0-beta"), DEV_VERSION);
    assert_eq!(
        metadata_url(MetaVehicle::Copter, "4.6.2"),
        "https://autotest.ardupilot.org/Parameters/versioned/Copter/stable-4.6.2/apm.pdef.xml"
    );
    assert_eq!(
        metadata_url(MetaVehicle::Rover, DEV_VERSION),
        "https://autotest.ardupilot.org/Parameters/APMrover2/apm.pdef.xml"
    );
    assert_eq!(vehicle_for(VehicleClass::QuadPlane), Some(MetaVehicle::Plane));
    assert_eq!(vehicle_for(VehicleClass::Other), None);
}

#[test]
fn keeps_self_closing_values_and_bits() {
    let xml = r#"<paramfile><parameters name="X">
      <param humanName="Mode" name="ArduCopter:MODE" documentation="" user="Standard">
        <values><value code="0">Off</value><value code="1"/><value code="2"></value></values>
      </param>
      <param humanName="Opts" name="ArduCopter:OPTS" documentation="" user="Standard">
        <bitmask><bit code="0">A</bit><bit code="3"/></bitmask>
      </param>
    </parameters></paramfile>"#;
    let params = parse_pdef(xml).expect("parses");
    let codes: Vec<i64> = params[0].options.iter().map(|o| o.value as i64).collect();
    assert_eq!(codes, [0, 1, 2]);
    let bits: Vec<u32> = params[1].bits.iter().map(|b| u32::from(b.bit)).collect();
    assert_eq!(bits, [0, 3]);
    assert_eq!(params[1].bits[1].label, "");
}
