//! Die Bausteine einer MP4-Datei: Kästen mit Länge, vierstelligem Namen und Inhalt.

/// Liest der Reihe nach Zahlen aus einem Kasten; hinter dem Ende gibt es nichts mehr statt eines Absturzes.
pub(super) struct Leser<'a>(pub &'a [u8]);

impl<'a> Leser<'a> {
    pub fn bytes(&mut self, anzahl: usize) -> Option<&'a [u8]> {
        let (vorn, rest) = self.0.split_at_checked(anzahl)?;
        self.0 = rest;
        Some(vorn)
    }

    pub fn u32(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(self.bytes(4)?.try_into().ok()?))
    }

    pub fn u64(&mut self) -> Option<u64> {
        Some(u64::from_be_bytes(self.bytes(8)?.try_into().ok()?))
    }

    /// Fassung eines Kastens, der mit Fassung und Schaltern beginnt.
    pub fn fassung(&mut self) -> Option<u8> {
        Some(self.bytes(4)?[0])
    }

    /// Eine Angabe, die ab Fassung 1 acht statt vier Bytes hat.
    pub fn breit(&mut self, fassung: u8) -> Option<u64> {
        if fassung == 0 {
            self.u32().map(u64::from)
        } else {
            self.u64()
        }
    }
}

/// Die Kästen in einem Inhalt, der nur aus Kästen besteht.
pub(super) fn kaesten(inhalt: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut leser = Leser(inhalt);
    std::iter::from_fn(move || {
        let laenge = leser.u32()? as usize;
        let name = leser.bytes(4)?.try_into().ok()?;
        let innen = match laenge {
            0 => leser.0.len(),
            1 => usize::try_from(leser.u64()?).ok()?.checked_sub(16)?,
            _ => laenge.checked_sub(8)?,
        };
        Some((name, leser.bytes(innen)?))
    })
}

pub(super) fn finden<'a>(inhalt: &'a [u8], weg: &[&[u8; 4]]) -> Option<&'a [u8]> {
    weg.iter().try_fold(inhalt, |ort, name| kaesten(ort).find(|(n, _)| n == *name).map(|(_, innen)| innen))
}

/// Baut einen Kasten aus Teilen.
pub(super) fn kasten(name: &[u8; 4], teile: &[&[u8]]) -> Vec<u8> {
    let laenge = 8 + teile.iter().map(|t| t.len()).sum::<usize>();
    let mut aus = Vec::with_capacity(laenge);
    aus.extend(u32::try_from(laenge).expect("Verzeichnis einer MP4-Datei über 4 GB").to_be_bytes());
    aus.extend(name);
    teile.iter().for_each(|t| aus.extend(*t));
    aus
}

/// Baut einen Kasten, der mit Fassung und Schaltern beginnt.
pub(super) fn voller_kasten(name: &[u8; 4], fassung: u8, schalter: u32, teile: &[&[u8]]) -> Vec<u8> {
    let kopf = (u32::from(fassung) << 24 | schalter).to_be_bytes();
    let mut alle: Vec<&[u8]> = vec![&kopf];
    alle.extend(teile);
    kasten(name, &alle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hin_und_zurueck() {
        let innen = kasten(b"abcd", &[&[1, 2], &[3]]);
        let aussen = kasten(b"wxyz", &[&innen, &voller_kasten(b"voll", 1, 7, &[&[9]])]);
        assert_eq!(finden(&aussen, &[b"wxyz", b"abcd"]), Some(&[1u8, 2, 3][..]));
        assert_eq!(finden(&aussen, &[b"wxyz", b"voll"]), Some(&[1u8, 0, 0, 7, 9][..]));
        assert_eq!(finden(&aussen, &[b"nein"]), None);
    }

    #[test]
    fn abgeschnittene_kaesten_enden_still() {
        let ganz = kasten(b"abcd", &[&[1, 2, 3]]);
        assert_eq!(kaesten(&ganz[..9]).count(), 0);
        assert_eq!(kaesten(&[0, 0, 0, 3, 1, 1, 1, 1]).count(), 0);
    }
}
