use super::*;

const CRASH: &[u8] = include_bytes!("../../tests/fixtures/Report.wer");

fn utf16(text: &str) -> Vec<u8> {
    let units = std::iter::once(0xFEFF).chain(text.encode_utf16());
    units.flat_map(u16::to_le_bytes).collect()
}
fn report(text: &str) -> Report {
    read(&utf16(text)).unwrap()
}
/// The fixture in another language of Windows.
fn german() -> String {
    let text = String::from_utf8(plain(CRASH).into_owned()).unwrap();
    text.replace("Application Name", "Anwendungsname")
        .replace("Fault Module Name", "Name des Fehlermoduls")
        .replace("Exception Code", "Ausnahmecode")
        .replace("Exception Offset", "Ausnahmeoffset")
}

#[test]
fn a_crash() {
    assert_eq!(
        read(CRASH).unwrap(),
        Report {
            event: Some("APPCRASH".into()),
            program: Some("SkyrimSE.exe".into()),
            module: Some("SomeMod.dll".into()),
            code: Some(0xC000_0005),
            offset: Some(0x12345),
            // 2025-12-26 14:56:07 UTC
            time: Some(1_766_760_967_890),
        }
    );
}

#[test]
fn names_in_another_language() {
    assert_eq!(report(&german()), read(CRASH).unwrap());
    // Here the last two change places.
    let blocked = german()
        .replace("APPCRASH", "BEX64")
        .replace("Sig[6].Value=c0000005", "Sig[6].Value=0000000000012345")
        .replace("Sig[7].Value=0000000000012345", "Sig[7].Value=c0000409");
    let blocked = report(&blocked);
    assert_eq!(
        (blocked.code, blocked.offset),
        (Some(0xC000_0409), Some(0x12345))
    );
}

#[test]
fn a_hang_names_no_module() {
    let hang = "EventType=AppHangB1\r\nSig[0].Name=Anwendungsname\r\nSig[0].Value=SkyrimSE.exe\r\nSig[3].Name=Hang Signature\r\nSig[3].Value=1a2b\r\n";
    let hang = report(hang);
    assert_eq!(hang.program.as_deref(), Some("SkyrimSE.exe"));
    assert_eq!((hang.module, hang.code, hang.offset), (None, None, None));
}

#[test]
fn damaged_reports() {
    assert_eq!(read(b""), None);
    assert_eq!(read(&utf16("Hello=1")), None);
    let odd = report("EventType=APPCRASH\r\nEventTime=x\r\nSig[99999999999].Value=1\r\nSig[6].Value=zz\r\nSig[7].Value=FFFFFFFFFFFFFFFF\r\n");
    assert_eq!((odd.time, odd.code, odd.offset), (None, None, None));
}
