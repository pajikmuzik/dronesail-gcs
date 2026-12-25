use std::collections::BTreeMap;

use super::*;

/// A vehicle with a disk that answers like ArduPilot's `GCS_FTP`: one open
/// file, and a request with the number of the last one gets the last answer.
pub(crate) struct FakeDisk {
    /// `None` is a folder.
    pub(crate) files: BTreeMap<String, Option<Vec<u8>>>,
    /// Path and whether it is written.
    open: Option<(String, bool)>,
    last: Option<(u8, Vec<Packet>)>,
    /// Firmware before `ListDirectoryWithTime`.
    old: bool,
    /// Rename replaces what is there, as on Linux.
    posix: bool,
    /// Writes past this length are acknowledged but lost.
    space: usize,
    /// Refuse this request with these bytes.
    refuse: Option<(Opcode, Vec<u8>)>,
    /// Every request carried out, without repeats.
    pub(crate) log: Vec<Opcode>,
}

const TIME: u32 = 1_700_000_000;

impl FakeDisk {
    pub(crate) fn new(files: &[(&str, Option<&[u8]>)]) -> Self {
        Self {
            files: files
                .iter()
                .map(|(path, data)| ((*path).to_owned(), data.map(<[u8]>::to_vec)))
                .collect(),
            open: None,
            last: None,
            old: false,
            posix: false,
            space: usize::MAX,
            refuse: None,
            log: Vec::new(),
        }
    }

    fn names(&self) -> Vec<&str> {
        self.files.keys().map(String::as_str).collect()
    }

    fn page(&self, folder: &str, skip: usize, with_time: bool) -> Result<Vec<u8>, Vec<u8>> {
        if folder != "/" && self.files.get(folder) != Some(&None) {
            return Err(vec![10]);
        }
        let inside = format!("{}/", folder.trim_end_matches('/'));
        let mut entries = vec![b"D.\0".to_vec(), b"D..\0".to_vec()];
        if with_time {
            entries.push(b"S\0".to_vec());
        }
        for (path, data) in &self.files {
            let Some(name) = path.strip_prefix(&inside).filter(|n| !n.contains('/')) else {
                continue;
            };
            let time = if with_time {
                format!("\t{TIME}")
            } else {
                String::new()
            };
            // Older firmware ends an entry with two zeros.
            let end = if self.old { "\0\0" } else { "\0" };
            entries.push(
                match data {
                    Some(data) => format!("F{name}\t{}{time}{end}", data.len()),
                    None if with_time => format!("D{name}\t0{time}{end}"),
                    None => format!("D{name}{end}"),
                }
                .into_bytes(),
            );
        }
        let mut out = Vec::new();
        for entry in entries.into_iter().skip(skip) {
            if out.len() + entry.len() > MAX_DATA {
                break;
            }
            out.extend(entry);
        }
        if out.is_empty() { Err(vec![6]) } else { Ok(out) }
    }

    fn remove(&mut self, path: &str) -> Result<Vec<u8>, Vec<u8>> {
        let inside = format!("{path}/");
        if self.files.keys().any(|p| p.starts_with(&inside)) {
            return Err(vec![2, 13]);
        }
        self.files.remove(path).map(|_| Vec::new()).ok_or(vec![10])
    }

    fn carry_out(&mut self, opcode: Opcode, req: &Packet) -> Result<Vec<u8>, Vec<u8>> {
        let text = String::from_utf8(req.data.clone()).unwrap_or_default();
        match opcode {
            Opcode::ListDirectoryWithTime if self.old => Err(vec![1]),
            Opcode::ListDirectory => self.page(&text, req.offset as usize, false),
            Opcode::ListDirectoryWithTime => self.page(&text, req.offset as usize, true),
            Opcode::OpenFileRO | Opcode::CreateFile if self.open.is_some() => Err(vec![1]),
            Opcode::OpenFileRO => {
                let len = self
                    .files
                    .get(&text)
                    .ok_or(vec![10])?
                    .as_ref()
                    .map_or(0, Vec::len);
                self.open = Some((text, false));
                Ok((len as u32).to_le_bytes().to_vec())
            }
            Opcode::CreateFile => {
                self.files.insert(text.clone(), Some(Vec::new()));
                self.open = Some((text, true));
                Ok(Vec::new())
            }
            Opcode::WriteFile => {
                let Some((path, true)) = &self.open else {
                    return Err(vec![10]);
                };
                let file = self.files.get_mut(path).unwrap().as_mut().unwrap();
                assert_eq!(file.len().min(self.space), (req.offset as usize).min(self.space));
                file.extend(&req.data);
                file.truncate(self.space);
                Ok(Vec::new())
            }
            Opcode::ReadFile => {
                let path = &self.open.as_ref().unwrap().0;
                let file = self.files[path].as_ref().unwrap();
                let from = req.offset as usize;
                Ok(file[from..file.len().min(from + req.data.len())].to_vec())
            }
            Opcode::TerminateSession => {
                self.open = None;
                Ok(Vec::new())
            }
            Opcode::CalcFileCRC32 => {
                let file = self.files.get(&text).ok_or(vec![10])?.as_ref().unwrap();
                Ok(crc32(file).to_le_bytes().to_vec())
            }
            Opcode::RemoveFile | Opcode::RemoveDirectory => self.remove(&text),
            Opcode::CreateDirectory if self.files.contains_key(&text) => Err(vec![8]),
            Opcode::CreateDirectory => {
                self.files.insert(text, None);
                Ok(Vec::new())
            }
            Opcode::Rename => {
                let (from, to) = text.split_once('\0').unwrap();
                if !self.files.contains_key(from) {
                    return Err(vec![10]);
                }
                if !self.posix && self.files.contains_key(to) {
                    return Err(vec![8]);
                }
                let file = self.files.remove(from).unwrap();
                self.files.insert(to.to_owned(), file);
                Ok(Vec::new())
            }
            other => panic!("{other:?}"),
        }
    }

    pub(crate) fn handle(&mut self, req: &Packet) -> Vec<Packet> {
        if let Some((opcode, last)) = &self.last
            && *opcode == req.opcode
            && last.first().is_some_and(|l| l.seq == req.seq.wrapping_add(1))
        {
            return last.clone();
        }
        let opcode = Opcode::from_u8(req.opcode).unwrap();
        self.log.push(opcode);
        let reply = |ack: bool, data: Vec<u8>, i: u16, offset: u32| Packet {
            seq: req.seq.wrapping_add(1 + i),
            session: req.session,
            opcode: if ack { Opcode::Ack } else { Opcode::Nak } as u8,
            req_opcode: req.opcode,
            burst_complete: false,
            offset,
            data,
        };
        let replies = match &self.refuse {
            Some((refused, why)) if *refused == opcode => vec![reply(false, why.clone(), 0, 0)],
            _ if opcode == Opcode::BurstReadFile => {
                let path = self.open.as_ref().unwrap().0.clone();
                let file = self.files[&path].as_ref().unwrap();
                let from = req.offset as usize;
                let mut out: Vec<Packet> = file[from.min(file.len())..]
                    .chunks(MAX_DATA)
                    .enumerate()
                    .map(|(i, c)| reply(true, c.to_vec(), i as u16, (from + i * MAX_DATA) as u32))
                    .collect();
                out.push(reply(false, vec![6], out.len() as u16, file.len() as u32));
                out
            }
            _ => match self.carry_out(opcode, req) {
                Ok(data) => vec![reply(true, data, 0, req.offset)],
                Err(data) => vec![reply(false, data, 0, req.offset)],
            },
        };
        self.last = Some((req.opcode, replies.clone()));
        replies
    }
}

struct Ran {
    outcome: FileOutcome,
    file: Vec<u8>,
}

/// Runs a job to its end. `lose` says which answers are lost, counted from 0.
fn run_with(disk: &mut FakeDisk, op: FileOp, lose: &[usize], stop: Option<(usize, FileError)>) -> Ran {
    let mut now = Instant::now();
    // Every job here starts with the same number.
    disk.last = None;
    let (mut job, first) = FileJob::start(op, 77, now).unwrap();
    let mut queue = VecDeque::from([first]);
    let mut file = Vec::new();
    let mut answers = 0;
    let mut asked = 0;
    for _ in 0..100_000 {
        let mut steps = Vec::new();
        if let Some((at, error)) = &stop
            && asked == *at
        {
            asked += 1;
            queue.clear();
            steps.push(job.stop(error.clone(), now));
        } else if let Some(packet) = queue.pop_front() {
            asked += 1;
            for answer in disk.handle(&packet) {
                answers += 1;
                if !lose.contains(&(answers - 1)) {
                    steps.push(job.on_packet(&answer, now));
                }
            }
        } else {
            now += REPLY_TIMEOUT;
            steps.push(job.tick(now));
        }
        for step in steps {
            queue.extend(step.send);
            if let Some((offset, bytes)) = step.write {
                let end = offset as usize + bytes.len();
                file.resize(file.len().max(end), 0);
                file[offset as usize..end].copy_from_slice(&bytes);
            }
            if let Some(outcome) = step.done {
                for packet in queue {
                    disk.handle(&packet);
                }
                return Ran { outcome, file };
            }
        }
    }
    panic!("never ended");
}

fn run(disk: &mut FakeDisk, op: FileOp) -> FileOutcome {
    run_with(disk, op, &[], None).outcome
}

fn failed(error: FileError) -> FileOutcome {
    FileOutcome::failed(error)
}

fn list(path: &str) -> FileOp {
    FileOp::List { path: path.into() }
}

fn upload(path: &str, data: &[u8], replace: bool) -> FileOp {
    FileOp::Upload {
        path: path.into(),
        data: data.to_vec(),
        replace,
    }
}

fn remove(items: &[(&str, bool)]) -> FileOp {
    FileOp::Change(FileChange::Remove {
        items: items
            .iter()
            .map(|(path, is_dir)| FileRemoval {
                path: (*path).into(),
                is_dir: *is_dir,
            })
            .collect(),
    })
}

fn rename(from: &str, to: &str) -> FileOp {
    FileOp::Change(FileChange::Rename {
        from: from.into(),
        to: to.into(),
    })
}

fn found(outcome: FileOutcome) -> Vec<VehicleFile> {
    match outcome {
        FileOutcome::Listed(files) => files,
        other => panic!("{other:?}"),
    }
}

fn big_folder() -> FakeDisk {
    let mut disk = FakeDisk::new(&[("/logs", None), ("/logs/old", None)]);
    for i in 0..60 {
        disk.files.insert(format!("/logs/{i:08}.BIN"), Some(vec![0; i]));
    }
    disk
}

#[test]
fn lists_a_folder_over_several_packets() {
    for old in [false, true] {
        let mut disk = big_folder();
        disk.old = old;
        let files = found(run(&mut disk, list("/logs")));
        assert_eq!(files.len(), 61, "old: {old}");
        let last = files.iter().find(|f| f.name == "00000059.BIN").unwrap();
        assert_eq!(
            last,
            &VehicleFile {
                name: "00000059.BIN".into(),
                path: "/logs/00000059.BIN".into(),
                is_dir: false,
                size_bytes: Some(59),
                modified_utc_s: (!old).then_some(TIME),
            }
        );
        let folder = files.iter().find(|f| f.is_dir).unwrap();
        assert_eq!((folder.name.as_str(), folder.size_bytes), ("old", None));
    }
}

#[test]
fn lost_answers_do_not_change_a_listing() {
    let whole = found(run(&mut big_folder(), list("/logs")));
    let ran = run_with(&mut big_folder(), list("/logs"), &[0, 2, 3, 6], None);
    assert_eq!(found(ran.outcome), whole);
}

#[test]
fn an_empty_or_missing_folder() {
    let mut disk = FakeDisk::new(&[("/logs", None)]);
    assert_eq!(run(&mut disk, list("/logs")), FileOutcome::Listed(Vec::new()));
    assert_eq!(run(&mut disk, list("/nothing")), failed(FileError::NotFound));
    let everything: Vec<usize> = (0..100).collect();
    let silent = run_with(&mut disk, list("/logs"), &everything, None);
    assert_eq!(silent.outcome, failed(FileError::TimedOut));
}

#[test]
fn files_written_only_when_read_have_no_size() {
    let mut disk = FakeDisk::new(&[("@SYS", None), ("@SYS/storage.bin", Some(&[1; 16]))]);
    let placeholder = vec![0; SYS_PLACEHOLDER_SIZE as usize];
    disk.files.insert("@SYS/threads.txt".into(), Some(placeholder));
    let files = found(run(&mut disk, list("@SYS")));
    let sizes: Vec<_> = files.iter().map(|f| (f.path.as_str(), f.size_bytes)).collect();
    assert_eq!(
        sizes,
        [("@SYS/storage.bin", Some(16)), ("@SYS/threads.txt", None)]
    );
}

fn tree() -> FakeDisk {
    FakeDisk::new(&[
        ("/a", None),
        ("/a/1.txt", Some(b"1")),
        ("/a/b", None),
        ("/a/b/2.txt", Some(b"22")),
        ("/a/b/c", None),
        ("/z", None),
        ("/z/3.txt", Some(b"333")),
        ("/other.txt", Some(b"")),
    ])
}

#[test]
fn finds_everything_inside_folders() {
    let op = FileOp::Search {
        folders: vec!["/a".into(), "/z".into()],
    };
    let mut paths: Vec<_> = found(run(&mut tree(), op)).into_iter().map(|f| f.path).collect();
    paths.sort();
    assert_eq!(paths, ["/a/1.txt", "/a/b", "/a/b/2.txt", "/a/b/c", "/z/3.txt"]);
}

#[test]
fn gives_up_on_endless_folders() {
    let mut disk = FakeDisk::new(&[]);
    let mut path = String::new();
    for _ in 0..MAX_DEPTH + 3 {
        path.push_str("/d");
        disk.files.insert(path.clone(), None);
    }
    let op = FileOp::Search {
        folders: vec!["/d".into()],
    };
    assert_eq!(run(&mut disk, op), failed(FileError::TooMany));
}

#[test]
fn downloads_a_file_and_closes_it() {
    let data: Vec<u8> = (0..5000).map(|i| (i % 251) as u8).collect();
    let mut disk = FakeDisk::new(&[("/x.bin", Some(&data))]);
    let op = || FileOp::Download {
        path: "/x.bin".into(),
    };
    for lose in [&[][..], &[0, 4, 9]] {
        let ran = run_with(&mut disk, op(), lose, None);
        assert_eq!(ran.outcome, FileOutcome::Downloaded { bytes: 5000 });
        assert!(ran.file == data);
        assert_eq!(disk.open, None);
    }
    // Stopped: closed as well.
    let ran = run_with(&mut disk, op(), &[], Some((1, FileError::Armed)));
    assert_eq!(ran.outcome, failed(FileError::Armed));
    assert_eq!(disk.open, None);
}

#[test]
fn a_file_left_open_does_not_block_the_next_one() {
    let mut disk = FakeDisk::new(&[("/x", Some(b"x"))]);
    disk.open = Some(("/x".into(), false));
    let op = FileOp::Download { path: "/x".into() };
    assert_eq!(run(&mut disk, op), FileOutcome::Downloaded { bytes: 1 });
    assert!(!disk.log.contains(&Opcode::ResetSessions), "only our session");

    disk.open = Some(("/x".into(), false));
    assert_eq!(run(&mut disk, upload("/y", b"y", false)), FileOutcome::Changed);
}

#[test]
fn uploads_under_another_name_until_it_is_checked() {
    let data: Vec<u8> = (0..1000).map(|i| (i % 7) as u8).collect();
    let mut disk = FakeDisk::new(&[("/scripts", None)]);
    let outcome = run(&mut disk, upload("/scripts/a.lua", &data, false));
    assert_eq!(outcome, FileOutcome::Changed);
    assert_eq!(disk.names(), ["/scripts", "/scripts/a.lua"]);
    assert_eq!(disk.files["/scripts/a.lua"].as_deref(), Some(&data[..]));
    use Opcode as O;
    let write = [O::WriteFile; 5];
    let expected = [
        &[O::OpenFileRO, O::OpenFileRO, O::CreateFile][..],
        &write,
        &[O::TerminateSession, O::CalcFileCRC32, O::Rename],
    ]
    .concat();
    assert_eq!(disk.log, expected);

    assert_eq!(
        run(&mut disk, upload("/empty.txt", b"", false)),
        FileOutcome::Changed
    );
    assert_eq!(disk.files["/empty.txt"].as_deref(), Some(&[][..]));
}

#[test]
fn an_upload_survives_any_lost_answer() {
    let data = vec![9; 600];
    for replace in [false, true] {
        for lost in 0..10 {
            for posix in [false, true] {
                let mut disk = FakeDisk::new(&[("/s", None)]);
                disk.posix = posix;
                if replace {
                    disk.files.insert("/s/a.lua".into(), Some(b"old".to_vec()));
                }
                let ran = run_with(&mut disk, upload("/s/a.lua", &data, replace), &[lost], None);
                assert_eq!(ran.outcome, FileOutcome::Changed, "lost {lost}");
                assert_eq!(disk.names(), ["/s", "/s/a.lua"]);
                assert_eq!(disk.files["/s/a.lua"].as_ref(), Some(&data));
            }
        }
    }
}

#[test]
fn never_replaces_a_file_unasked() {
    // Linux would replace it without a word.
    for posix in [false, true] {
        let mut disk = FakeDisk::new(&[("/a.lua", Some(b"old")), ("/b.lua", Some(b"b"))]);
        disk.posix = posix;
        assert_eq!(
            run(&mut disk, upload("/a.lua", b"new", false)),
            failed(FileError::Exists)
        );
        assert_eq!(
            run(&mut disk, rename("/b.lua", "/a.lua")),
            failed(FileError::Exists)
        );
        assert_eq!(disk.names(), ["/a.lua", "/b.lua"]);
        assert_eq!(disk.files["/a.lua"].as_deref(), Some(&b"old"[..]));
        assert_eq!(disk.open, None);
    }
}

#[test]
fn a_damaged_upload_is_removed_and_the_old_file_stays() {
    let mut disk = FakeDisk::new(&[("/a.lua", Some(b"old"))]);
    disk.space = 300;
    let outcome = run(&mut disk, upload("/a.lua", &[1; 600], true));
    assert_eq!(outcome, failed(FileError::Damaged));
    assert_eq!(disk.files["/a.lua"].as_deref(), Some(&b"old"[..]));
    assert_eq!(disk.names(), ["/a.lua"]);

    disk.refuse = Some((Opcode::WriteFile, vec![2, ENOSPC]));
    let outcome = run(&mut disk, upload("/a.lua", b"new", true));
    assert_eq!(outcome, failed(FileError::Full));
    assert_eq!(disk.names(), ["/a.lua"]);
}

#[test]
fn says_where_the_upload_is_when_it_cannot_take_its_name() {
    let mut disk = FakeDisk::new(&[("/a.lua", Some(b"old"))]);
    disk.refuse = Some((Opcode::Rename, vec![2, 5]));
    let outcome = run(&mut disk, upload("/a.lua", b"new", true));
    let name = "a.lua.part".into();
    assert_eq!(outcome, failed(FileError::NotInPlace { name }));
    assert_eq!(disk.names(), ["/a.lua.part"]);
}

#[test]
fn never_empties_a_part_file_unasked() {
    let mut disk = FakeDisk::new(&[("/a.lua.part", Some(b"mine"))]);
    let outcome = run(&mut disk, upload("/a.lua", b"new", false));
    assert_eq!(outcome, failed(FileError::Exists));
    assert_eq!(disk.files["/a.lua.part"].as_deref(), Some(&b"mine"[..]));
    assert_eq!(disk.open, None);
    assert_eq!(
        run(&mut disk, upload("/a.lua", b"new", true)),
        FileOutcome::Changed
    );
    assert_eq!(disk.names(), ["/a.lua"]);
}

/// Answers until the vehicle has carried out `last`, whose answer is lost.
fn up_to(disk: &mut FakeDisk, op: FileOp, last: Opcode, now: Instant) -> FileJob {
    let (mut job, mut packet) = FileJob::start(op, 77, now).unwrap();
    loop {
        let answers = disk.handle(&packet);
        if packet.opcode == last as u8 {
            return job;
        }
        packet = job.on_packet(&answers[0], now).send.remove(0);
    }
}

#[test]
fn says_where_the_upload_is_when_the_vehicle_goes_silent_in_between() {
    for last in [Opcode::RemoveFile, Opcode::Rename] {
        let mut now = Instant::now();
        let mut disk = FakeDisk::new(&[("/a.lua", Some(b"old"))]);
        let mut job = up_to(&mut disk, upload("/a.lua", b"new", true), last, now);
        let name = "a.lua.part".to_owned();
        let not_in_place = failed(FileError::NotInPlace { name });
        assert_eq!(job.lost(), not_in_place);
        let outcome = loop {
            now += REPLY_TIMEOUT;
            if let Some(outcome) = job.tick(now).done {
                break outcome;
            }
        };
        assert_eq!(outcome, not_in_place);
    }
    let mut disk = FakeDisk::new(&[]);
    let job = up_to(
        &mut disk,
        upload("/a.lua", b"new", true),
        Opcode::WriteFile,
        Instant::now(),
    );
    assert_eq!(job.lost(), failed(FileError::LinkLost));
}

#[test]
fn a_stopped_upload_tidies_up_unless_armed() {
    for at in 1..12 {
        let mut disk = FakeDisk::new(&[("/a.lua", Some(b"old"))]);
        let op = || upload("/a.lua", &[1; 1200], true);
        let ran = run_with(&mut disk, op(), &[], Some((at, FileError::Cancelled)));
        assert_eq!(disk.open, None);
        assert_eq!(disk.names(), ["/a.lua"], "stopped at {at}: {:?}", ran.outcome);

        let mut disk = FakeDisk::new(&[("/a.lua", Some(b"old"))]);
        let ran = run_with(&mut disk, op(), &[], Some((at, FileError::Armed)));
        assert_eq!(disk.open, None);
        assert!(disk.files.contains_key("/a.lua"), "one whole file at any time");
        if ran.outcome != FileOutcome::Changed {
            assert!(
                !disk.log.contains(&Opcode::RemoveFile),
                "nothing deleted while armed"
            );
        }
    }
}

#[test]
fn deletes_folders_from_the_inside_out() {
    let mut disk = tree();
    let items = [
        ("/a", true),
        ("/a/b", true),
        ("/a/b/c", true),
        ("/a/1.txt", false),
        ("/a/b/2.txt", false),
        ("/gone.txt", false),
    ];
    assert_eq!(run(&mut disk, remove(&items)), FileOutcome::Changed);
    assert_eq!(disk.names(), ["/other.txt", "/z", "/z/3.txt"]);

    // Something came into the folder meanwhile: it stays.
    let outcome = run(&mut disk, remove(&[("/other.txt", false), ("/z", true)]));
    assert_eq!(
        outcome,
        FileOutcome::Failed {
            error: FileError::Refused { code: Some(13) },
            done: 1
        }
    );
    assert_eq!(disk.names(), ["/z", "/z/3.txt"]);
}

#[test]
fn renames_and_makes_folders() {
    let mut disk = tree();
    assert_eq!(
        run(&mut disk, rename("/other.txt", "/new.txt")),
        FileOutcome::Changed
    );
    assert_eq!(
        run(&mut disk, rename("/new.txt", "/NEW.txt")),
        FileOutcome::Changed
    );
    assert!(disk.files.contains_key("/NEW.txt"));
    let make = || FileOp::Change(FileChange::CreateFolder { path: "/n".into() });
    assert_eq!(run(&mut disk, make()), FileOutcome::Changed);
    assert_eq!(run(&mut disk, make()), failed(FileError::Exists));
}

/// The answer is lost, and by the time we ask again the vehicle has answered
/// someone else, so it carries the request out a second time.
#[test]
fn a_change_done_twice_is_still_done() {
    for op in [
        remove(&[("/other.txt", false)]),
        rename("/other.txt", "/OTHER.txt"),
        FileOp::Change(FileChange::CreateFolder { path: "/n".into() }),
    ] {
        let mut disk = tree();
        let now = Instant::now();
        let (mut job, first) = FileJob::start(op, 0, now).unwrap();
        disk.handle(&first);
        disk.last = None;
        let again = job.tick(now + REPLY_TIMEOUT).send;
        let answer = disk.handle(&again[0]);
        let step = job.on_packet(&answer[0], now + REPLY_TIMEOUT);
        assert_eq!(step.done, Some(FileOutcome::Changed));
    }
}

#[test]
fn a_new_job_is_never_taken_for_the_last_one() {
    let mut disk = FakeDisk::new(&[("/a", Some(b"")), ("/b", Some(b""))]);
    let now = Instant::now();
    let mut seq = 0;
    for path in ["/a", "/b"] {
        let (mut job, first) = FileJob::start(remove(&[(path, false)]), seq, now).unwrap();
        let answer = disk.handle(&first);
        assert_eq!(job.on_packet(&answer[0], now).done, Some(FileOutcome::Changed));
        seq = job.last_seq();
    }
    assert!(disk.files.is_empty());
}

#[test]
fn waits_for_a_free_session() {
    let mut disk = FakeDisk::new(&[("/a", None)]);
    let mut now = Instant::now();
    let (mut job, first) = FileJob::start(list("/a"), 0, now).unwrap();
    disk.refuse = Some((Opcode::ListDirectoryWithTime, vec![5]));
    assert_eq!(job.on_packet(&disk.handle(&first)[0], now), Step::default());
    disk.refuse = None;
    now += REPLY_TIMEOUT;
    let again = job.tick(now).send;
    let step = job.on_packet(&disk.handle(&again[0])[0], now);
    assert_eq!(step.done, None);
    assert_eq!(step.send.len(), 1, "the next page");
}

#[test]
fn refuses_paths_before_asking() {
    let start = |op| FileJob::start(op, 0, Instant::now()).map(|_| ()).unwrap_err();
    assert_eq!(start(list("logs")), FileError::BadName);
    assert_eq!(start(list("/logs/../x")), FileError::BadName);
    assert_eq!(
        start(list(&format!("/{}", "x".repeat(238)))),
        FileError::PathTooLong
    );
    // Would set parameters.
    for path in ["@PARAM/param.pck", "/@PARAM/param.pck"] {
        assert_eq!(start(upload(path, b"", true)), FileError::ReadOnly);
        assert_eq!(start(remove(&[(path, false)])), FileError::ReadOnly);
        assert_eq!(start(rename("/a", path)), FileError::ReadOnly);
    }
    assert_eq!(start(remove(&[("/", true)])), FileError::BadName);
    assert_eq!(start(remove(&[])), FileError::BadName);
    assert_eq!(start(upload("/a?.lua", b"", true)), FileError::BadName);
    assert_eq!(
        start(upload(&format!("/{}", "x".repeat(120)), b"", true)),
        FileError::PathTooLong
    );
    // ArduPilot would cut off the last letter of the new name.
    assert_eq!(
        start(rename("/a", &format!("/{}", "x".repeat(MAX_DATA - 4)))),
        FileError::PathTooLong
    );
    assert_eq!(
        start(upload("/a", &vec![0; MAX_UPLOAD + 1], true)),
        FileError::TooLarge
    );
    for bad in ["", " a", "a ", "a.", ".", "..", "a/b", "a\\b", "č.lua", "a\tb"] {
        assert!(!valid_name(bad), "{bad:?}");
    }
    for good in ["a.lua", ".hidden", "My script (2).lua"] {
        assert!(valid_name(good), "{good:?}");
    }
}

#[test]
fn checksum_is_ardupilots() {
    // The usual CRC-32 of "123456789" is 0xCBF43926; ArduPilot starts at 0
    // and does not invert.
    assert_eq!(crc32(b"123456789"), 0x2DFD_2D88);
    assert_eq!(crc32(b""), 0);
}
