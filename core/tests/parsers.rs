use memmap_core::collect::parsers::*;
use memmap_core::model::outermost_mac_app;

#[test]
fn parses_top_sizes() {
    assert_eq!(parse_size("88M"), 88 << 20);
    assert_eq!(parse_size("7873K"), 7873 << 10);
    assert_eq!(parse_size("23G"), 23 << 30);
    assert_eq!(parse_size("0B"), 0);
    assert_eq!(parse_size("1472M+"), 1472 << 20);
    assert_eq!(parse_size("-"), 0);
}

#[test]
fn parses_ps_with_spaces_in_command() {
    let rows = parse_ps("    1     0     0  15056 /sbin/launchd\n  612     1   501  117760 /Applications/Example App.app/Contents/MacOS/Example App\n");
    assert_eq!(
        rows[&612],
        PsRow {
            ppid: 1,
            uid: 501,
            rss: 117760 * 1024,
            comm: "/Applications/Example App.app/Contents/MacOS/Example App".into()
        }
    );
}

#[test]
fn parses_top_table_and_phys_mem() {
    let out = "PhysMem: 47G used (5480M wired, 23G compressor), 154M unused.\nPID    MEM   CMPRS\n5230   23G   14G\n35000  1472M 672M\n";
    let top = parse_top(out);
    assert!(top.used == 47 << 30 && top.compressor == 23 << 30);
    assert_eq!(top.per_pid[&35000], (1472 << 20, 672 << 20));
}

#[test]
fn parses_swap() {
    let (used, total) =
        parse_swap_usage("total = 6144.00M  used = 4885.00M  free = 1259.00M  (encrypted)");
    assert!(total == 6144 << 20 && used == 4885 << 20);
}

#[test]
fn finds_outermost_app() {
    assert_eq!(
        outermost_mac_app(
            "/Applications/Example.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper"
        )
        .as_deref(),
        Some("Example")
    );
    assert_eq!(outermost_mac_app("/usr/libexec/logd"), None);
}

#[test]
fn truncates_args() {
    let long = "x".repeat(5000);
    assert_eq!(
        parse_ps_args(&format!("  42 {long}\n"))[&42]
            .chars()
            .count(),
        4000
    );
}

#[test]
fn parses_procargs2_layout() {
    let mut buf = 2i32.to_le_bytes().to_vec();
    for s in [
        "/bin/tool",
        "",
        "",
        "/bin/tool",
        "--flag",
        "PWD=/Users/example/project",
        "SECRET=x",
        "CLAUDE_CODE_SESSION_ID=abc",
        "XPC_SERVICE_NAME=0",
        "",
    ] {
        buf.extend_from_slice(s.as_bytes());
        buf.push(0);
    }
    let parsed = parse_procargs2(&buf).unwrap();
    assert_eq!(parsed.args, "/bin/tool --flag");
    assert_eq!(parsed.env.len(), 3);
    assert_eq!(parsed.env["PWD"], "/Users/example/project");
    assert_eq!(parsed.env["CLAUDE_CODE_SESSION_ID"], "abc");
    assert_eq!(parsed.env["XPC_SERVICE_NAME"], "0");
}

#[test]
fn procargs2_survives_garbage_and_huge_args() {
    assert!(parse_procargs2(&[1, 2]).is_none());
    let mut buf = 1i32.to_le_bytes().to_vec();
    buf.extend_from_slice(b"/x");
    buf.extend_from_slice(&[0, 0xff, 0xfe]);
    buf.extend(std::iter::repeat_n(b'a', 6000));
    buf.extend_from_slice(&[0, 0]);
    assert_eq!(parse_procargs2(&buf).unwrap().args.chars().count(), 4000);
}
