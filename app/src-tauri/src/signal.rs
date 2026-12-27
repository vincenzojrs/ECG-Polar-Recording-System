//! Decodifica dei pacchetti della fascia, come in Sources/SignalCore.swift.

pub struct HrPacket {
    pub bpm: u16,
    pub contact: Option<bool>,
    pub rr: Vec<u16>,
}

impl HrPacket {
    pub fn decode(b: &[u8]) -> Result<Self, &'static str> {
        if b.len() < 2 {
            return Err("Pacchetto del battito troncato");
        }
        let flags = b[0];
        let wide = flags & 1 != 0;
        let mut p = if wide { 3 } else { 2 };
        if b.len() < p {
            return Err("Battito a 16 bit troncato");
        }
        let bpm = if wide {
            u16::from_le_bytes([b[1], b[2]])
        } else {
            b[1].into()
        };
        if flags & 8 != 0 {
            p += 2;
        }
        if p > b.len() {
            return Err("Campo energia troncato");
        }
        let mut rr = Vec::new();
        if flags & 16 != 0 {
            let (pairs, rest) = b[p..].as_chunks::<2>();
            if !rest.is_empty() {
                return Err("Campo R-R troncato");
            }
            rr = pairs.iter().map(|&pair| u16::from_le_bytes(pair)).collect();
        }
        let contact = (flags & 4 != 0).then_some(flags & 2 != 0);
        Ok(Self { bpm, contact, rr })
    }
}

pub struct EcgFrame {
    pub last_sensor_ns: i64,
    pub microvolts: Vec<i32>,
}

impl EcgFrame {
    pub fn decode(b: &[u8]) -> Result<Self, &'static str> {
        const BAD: &str = "Pacchetto ECG non supportato o troncato (atteso tipo grezzo 0)";
        if b.len() < 13 || b[0] != 0 || b[9] != 0 || !(b.len() - 10).is_multiple_of(3) {
            return Err(BAD);
        }
        let timestamp = u64::from_le_bytes(b[1..9].try_into().map_err(|_| BAD)?);
        if timestamp >= i64::MAX as u64 {
            return Err("Timestamp ECG fuori scala");
        }
        // I tre byte nella parte alta, poi lo scorrimento aritmetico estende il segno.
        let microvolts = b[10..]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8)
            .collect();
        Ok(Self {
            last_sensor_ns: timestamp as i64,
            microvolts,
        })
    }
}
