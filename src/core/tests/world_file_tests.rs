use super::*;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("foundry-world-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn it_round_trips_and_missing_fields_default() {
    let d = dir("round");
    assert_eq!(read(&d).unwrap(), Loaded::Missing);
    let mut file = WorldFile { version: VERSION, faction_clock: 77, roster: Some(Roster::new(5)), ..WorldFile::default() };
    file.evolution.evolution.set_permille(300);
    file.evolution.today.kills = 3;
    write(&d, &file.encode()).unwrap();
    assert_eq!(read(&d).unwrap(), Loaded::Found(Box::new(file)));
    write(&d, "{}").unwrap();
    assert_eq!(read(&d).unwrap(), Loaded::Found(Box::default()));
    assert!(!d.join("world.json.tmp").exists());
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn the_faction_clock_follows_the_speed_and_never_goes_back() {
    let (mut clock, mut seen) = (100, None);
    advance_clock(&mut clock, &mut seen, 5_000, 1000);
    assert_eq!(clock, 100, "the first look only notes the time");
    advance_clock(&mut clock, &mut seen, 5_002, 1000);
    assert_eq!(clock, 2_100);
    advance_clock(&mut clock, &mut seen, 10, 1);
    assert_eq!(clock, 2_100);
    advance_clock(&mut clock, &mut seen, 11, 1);
    assert_eq!(clock, 2_101);
}

#[test]
fn a_bad_file_is_kept() {
    let d = dir("bad");
    for (n, text) in ["not json", "{\"version\":999}"].into_iter().enumerate() {
        write(&d, text).unwrap();
        let Loaded::Bad(bad) = read(&d).unwrap() else { panic!("{text}") };
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), text);
        assert!(!d.join(FILE).exists());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), n + 1);
    }
    std::fs::remove_dir_all(d).unwrap();
}
