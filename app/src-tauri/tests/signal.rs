// Stessi casi e valori di Tests/CoreTests.swift.
use polarpap::signal::{EcgFrame, HrPacket};

#[test]
fn hr_contatto_e_piu_rr() {
    let hr = HrPacket::decode(&[0x16, 60, 0x00, 0x04, 0x80, 0x03]).unwrap();
    assert_eq!(
        (hr.bpm, hr.contact, hr.rr),
        (60, Some(true), vec![1024, 896])
    );
}

#[test]
fn hr_16_bit_con_energia() {
    let hr = HrPacket::decode(&[0x19, 0x2c, 0x01, 0xff, 0, 0, 4]).unwrap();
    assert_eq!((hr.bpm, hr.contact, hr.rr), (300, None, vec![1024]));
}

#[test]
fn hr_pacchetti_corti() {
    let corti: [&[u8]; 5] = [&[], &[1], &[1, 60], &[0x10, 60, 1], &[0x08, 60, 1]];
    for b in corti {
        assert!(HrPacket::decode(b).is_err(), "{b:?}");
    }
}

const SENSOR: u64 = 600_000_000_000_000_000;

fn ecg_bytes() -> Vec<u8> {
    let mut b = vec![0];
    b.extend(SENSOR.to_le_bytes());
    b.extend([0, 0xff, 0xff, 0xff, 0, 0, 0x80, 0xff, 0xff, 0x7f]);
    b
}

#[test]
fn ecg_24_bit_con_segno_e_timestamp_le() {
    let f = EcgFrame::decode(&ecg_bytes()).unwrap();
    assert_eq!(f.last_sensor_ns, SENSOR as i64);
    assert_eq!(f.microvolts, [-1, -8_388_608, 8_388_607]);
}

#[test]
fn ecg_troncato() {
    let b = ecg_bytes();
    assert!(EcgFrame::decode(&b[..b.len() - 1]).is_err());
}

#[test]
fn ecg_compresso() {
    let mut b = ecg_bytes();
    b[9] = 0x80;
    assert!(EcgFrame::decode(&b).is_err());
}
