use std::path::PathBuf;

use super::*;

/// A file in a fresh temporary folder, holding `content`.
fn temp_file(name: &str, content: &[u8]) -> PathBuf {
    // Tests run in parallel: each file gets its own folder.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("superfastcsv-cli-test-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, content).unwrap();
    p
}

/// Runs a command on `path` with `args` (without printing its help).
fn cmd(name: &str, path: &std::path::Path, args: &[&str]) -> Result<i32, String> {
    let c = COMMANDS.iter().find(|c| c.name == name).unwrap();
    let mut all = vec![path.display().to_string()];
    all.extend(args.iter().map(|s| s.to_string()));
    let o = parse_opts(&all)?;
    (c.run)(&o)
}

const PEOPLE: &str = "id,name,city,age\r\n1,Ann,Lima,31\r\n2,Bob,Oslo,25\r\n3,Cy,Lima,40\r\n";

fn read(p: &std::path::Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn set_by_where_keeps_crlf() {
    let p = temp_file("a.csv", PEOPLE.as_bytes());
    assert_eq!(
        cmd(
            "set",
            &p,
            &["--column", "city", "--value", "Rome", "--where", "age>=31"]
        ),
        Ok(0)
    );
    assert_eq!(
        read(&p),
        "id,name,city,age\r\n1,Ann,Rome,31\r\n2,Bob,Oslo,25\r\n3,Cy,Rome,40\r\n"
    );
    // Nothing left to change: exit code 1, file untouched.
    assert_eq!(
        cmd(
            "set",
            &p,
            &["--column", "city", "--value", "Rome", "--where", "age>=31"]
        ),
        Ok(1)
    );
    // A row selector is required.
    assert!(cmd("set", &p, &["--column", "city", "--value", "X"]).is_err());
}

#[test]
fn set_a_single_cell_by_letter_and_row() {
    let p = temp_file("a.csv", PEOPLE.as_bytes());
    assert_eq!(
        cmd(
            "set",
            &p,
            &["--column", "B", "--row", "3", "--value", "Bo, the \"2nd\""]
        ),
        Ok(0)
    );
    assert!(read(&p).contains("2,\"Bo, the \"\"2nd\"\"\",Oslo,25"));
}

#[test]
fn dry_run_writes_nothing() {
    let p = temp_file("a.csv", PEOPLE.as_bytes());
    assert_eq!(
        cmd("replace", &p, &["--text", "Lima", "--with", "Quito", "--dry-run"]),
        Ok(0)
    );
    assert_eq!(read(&p), PEOPLE);
    assert_eq!(cmd("replace", &p, &["--text", "Lima", "--with", "Quito"]), Ok(0));
    assert_eq!(read(&p).matches("Quito").count(), 2);
}

#[test]
fn replace_with_regex_groups_skips_the_header() {
    let p = temp_file("a.csv", b"name\nann smith\nname\n");
    assert_eq!(
        cmd("replace", &p, &["--regex", "^(\\w+) (\\w+)$", "--with", "$2, $1"]),
        Ok(0)
    );
    assert_eq!(read(&p), "name\n\"smith, ann\"\nname\n");
}

#[test]
fn insert_rows_from_values_and_objects() {
    let p = temp_file("a.csv", PEOPLE.as_bytes());
    assert_eq!(
        cmd(
            "insert-rows",
            &p,
            &[
                "--values",
                "4,\"Di, Jr\",Rome,22",
                "--object",
                r#"{"name":"Ed","age":50,"id":5}"#
            ]
        ),
        Ok(0)
    );
    let t = read(&p);
    assert!(t.ends_with("4,\"Di, Jr\",Rome,22\r\n5,Ed,,50\r\n"), "{t}");
    // Before row 2 (the first data row).
    assert_eq!(cmd("insert-rows", &p, &["--values", "0,Zed,,1", "--at", "2"]), Ok(0));
    assert!(read(&p).starts_with("id,name,city,age\r\n0,Zed,,1\r\n1,Ann"));
    assert!(cmd("insert-rows", &p, &["--object", r#"{"nope":1}"#]).is_err());
}

#[test]
fn stdin_header_maps_columns() {
    let rows: ops::Rows = vec![vec!["id".into(), "name".into(), "city".into()]];
    let line = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(edit::header_map(&rows, 1, &line(&["City", "id"])), Some(vec![2, 0]));
    assert_eq!(edit::header_map(&rows, 1, &line(&["7", "Ann"])), None);
    assert_eq!(edit::header_map(&rows, 0, &line(&["id"])), None);
}

#[test]
fn delete_rows_by_where_and_range() {
    let p = temp_file("a.csv", PEOPLE.as_bytes());
    assert_eq!(cmd("delete-rows", &p, &["--where", "city=lima", "-i"]), Ok(0));
    assert_eq!(read(&p), "id,name,city,age\r\n2,Bob,Oslo,25\r\n");
    assert_eq!(cmd("delete-rows", &p, &["--where", "city=Lima"]), Ok(1));
    assert_eq!(cmd("delete-rows", &p, &["--rows", "2-"]), Ok(0));
    assert_eq!(read(&p), "id,name,city,age\r\n");
}

#[test]
fn column_edits() {
    let p = temp_file("a.tsv", b"a\tb\tc\n1\t2\t3\n");
    assert_eq!(
        cmd("insert-column", &p, &["--name", "x", "--value", "0", "--at", "b"]),
        Ok(0)
    );
    assert_eq!(read(&p), "a\tx\tb\tc\n1\t0\t2\t3\n");
    assert_eq!(cmd("insert-column", &p, &["--name", "last"]), Ok(0));
    assert_eq!(read(&p), "a\tx\tb\tc\tlast\n1\t0\t2\t3\t\n");
    assert_eq!(cmd("move-column", &p, &["--column", "last", "--to", "1"]), Ok(0));
    assert_eq!(read(&p), "last\ta\tx\tb\tc\n\t1\t0\t2\t3\n");
    assert_eq!(cmd("move-column", &p, &["--column", "last", "--to", "end"]), Ok(0));
    assert_eq!(read(&p), "a\tx\tb\tc\tlast\n1\t0\t2\t3\t\n");
    assert_eq!(cmd("move-column", &p, &["--column", "a", "--to", "1"]), Ok(1));
    assert_eq!(cmd("delete-columns", &p, &["--columns", "x,last"]), Ok(0));
    assert_eq!(read(&p), "a\tb\tc\n1\t2\t3\n");
    assert_eq!(cmd("rename-column", &p, &["--column", "2", "--name", "bee"]), Ok(0));
    assert_eq!(read(&p), "a\tbee\tc\n1\t2\t3\n");
}

#[test]
fn keeps_a_utf8_bom_and_refuses_lossy_files() {
    let mut bom = vec![0xEF, 0xBB, 0xBF];
    bom.extend_from_slice(b"k,v\nx,1\n");
    let p = temp_file("bom.csv", &bom);
    assert_eq!(cmd("set", &p, &["--column", "v", "--row", "2", "--value", "2"]), Ok(0));
    assert_eq!(std::fs::read(&p).unwrap()[..3], [0xEF, 0xBB, 0xBF]);

    // Valid as windows-1252 only when forced to UTF-8: lossy.
    let p = temp_file("bad.csv", b"k,v\nx,\xff\n");
    assert!(
        cmd(
            "set",
            &p,
            &["--column", "k", "--row", "2", "--value", "y", "--encoding", "UTF-8"]
        )
        .is_err()
    );
    // --out leaves the original alone, so it's allowed.
    let out = p.with_file_name("out.csv");
    let out_s = out.display().to_string();
    assert_eq!(
        cmd(
            "set",
            &p,
            &[
                "--column",
                "k",
                "--row",
                "2",
                "--value",
                "y",
                "--encoding",
                "UTF-8",
                "--out",
                &out_s
            ]
        ),
        Ok(0)
    );
    assert_eq!(std::fs::read(&p).unwrap(), b"k,v\nx,\xff\n");
}

#[test]
fn create_then_append() {
    let p = temp_file("new.csv", b"");
    std::fs::remove_file(&p).unwrap();
    assert_eq!(cmd("create", &p, &["--header", "id,name"]), Ok(0));
    assert!(cmd("create", &p, &["--header", "id,name"]).is_err());
    assert_eq!(cmd("insert-rows", &p, &["--object", r#"{"id":1,"name":"Ann"}"#]), Ok(0));
    let t = read(&p);
    let nl = if t.contains("\r\n") { "\r\n" } else { "\n" };
    assert_eq!(t, format!("id,name{nl}1,Ann{nl}"));
}

#[test]
fn transforms_write_in_place_only_when_asked() {
    let p = temp_file("a.csv", PEOPLE.as_bytes());
    let out = p.with_file_name("sorted.csv");
    let out_s = out.display().to_string();
    assert_eq!(cmd("sort", &p, &["--column", "age", "--out", &out_s]), Ok(0));
    assert_eq!(read(&p), PEOPLE);
    assert!(read(&out).starts_with("id,name,city,age\r\n2,Bob"));
    assert_eq!(cmd("sort", &p, &["--column", "age", "--desc", "--in-place"]), Ok(0));
    assert!(read(&p).starts_with("id,name,city,age\r\n3,Cy"));
}

#[test]
fn where_expressions() {
    let rows: ops::Rows = vec![
        vec!["name".into(), "age".into(), "note".into()],
        vec!["Ann".into(), "31".into(), String::new()],
        vec!["bob".into(), "x".into(), "Hello there".into()],
    ];
    let t = |expr: &str, ci: bool| -> Vec<bool> {
        let c = Cond::parse(expr, &rows, 1, ci).unwrap();
        rows[1..].iter().map(|r| c.test(r)).collect()
    };
    assert_eq!(t("age > 30", false), [true, false]);
    assert_eq!(t("age<=30", false), [false, false]);
    assert_eq!(t("age=31.0", false), [true, false]);
    assert_eq!(t("note=", false), [true, false]);
    assert_eq!(t("note!=", false), [false, true]);
    assert_eq!(t("note~there", false), [false, true]);
    assert_eq!(t("note!~there", false), [true, false]);
    assert_eq!(t("name=bob", false), [false, true]);
    assert_eq!(t("NAME=BOB", true), [false, true]);
    assert_eq!(t("name=~^[A-Z]", false), [true, false]);
    assert_eq!(t("name!=~^[A-Z]", false), [false, true]);
    assert!(Cond::parse("age", &rows, 1, false).is_err());
    assert!(Cond::parse("nope=1", &rows, 1, false).is_err());
}

#[test]
fn ranges_and_columns() {
    assert_eq!(parse_range("2,5-7,9-", 10), Ok(vec![1, 4, 5, 6, 8, 9]));
    assert_eq!(parse_range("-3", 10), Ok(vec![0, 1, 2]));
    assert_eq!(parse_range("8-end", 10), Ok(vec![7, 8, 9]));
    assert_eq!(parse_range("20-30", 10), Ok(vec![]));
    assert!(parse_range("5-2", 10).is_err());
    assert!(parse_range("0", 10).is_err());

    let rows: ops::Rows = vec![vec!["Id".into(), "full name".into()]];
    assert_eq!(resolve_col(&rows, 1, "full name"), Ok(1));
    assert_eq!(resolve_col(&rows, 1, "ID"), Ok(0));
    assert_eq!(resolve_col(&rows, 1, "2"), Ok(1));
    assert_eq!(resolve_col(&rows, 1, "AA"), Ok(26));
    assert!(resolve_col(&rows, 1, "0").is_err());
    assert!(resolve_col(&rows, 1, "missing").unwrap_err().contains("Id, full name"));
}

#[test]
fn convert_picks_the_delimiter_from_the_file_type() {
    let p = temp_file("a.csv", b"a,b\n1,\"x|y\"\n");
    let to = |name: &str, extra: &[&str]| {
        let out = p.with_file_name(name);
        let mut args = vec!["--out".to_string(), out.display().to_string()];
        args.extend(extra.iter().map(|s| s.to_string()));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        assert_eq!(cmd("convert", &p, &args), Ok(0));
        read(&out)
    };
    assert_eq!(to("b.tsv", &[]), "a\tb\n1\tx|y\n");
    assert_eq!(to("b.psv", &[]), "a|b\n1|\"x|y\"\n");
    assert_eq!(to("b.dsv", &["--out-delimiter", "^"]), "a^b\n1^x|y\n");
    // A .dsv opens with its delimiter detected.
    let back = p.with_file_name("b.dsv");
    assert_eq!(
        cmd(
            "convert",
            &back,
            &["--out", &p.with_file_name("c.csv").display().to_string()]
        ),
        Ok(0)
    );
    assert_eq!(read(&p.with_file_name("c.csv")), "a,b\n1,x|y\n");
}
