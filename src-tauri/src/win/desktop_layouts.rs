//! Saved arrangements of the desktop icons, kept in a small text file next
//! to config.json (desktop-layouts-v2.txt), newest last.
//!
//! Windows forgets where icons were when the screen size changes (a game
//! switching resolution, a monitor plugged in) and lays them out again.
//! With a saved arrangement for that screen size we can put them back.
//!
//! Pure data and file format here; reading and moving icons lives in
//! desktop_icons.rs.

use std::collections::HashMap;

/// An icon's identity (its ID list bytes) and where it sits.
pub type Layout = HashMap<Vec<u8>, (i32, i32)>;

/// Most arrangements kept. Older ones are dropped first.
pub const KEEP: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    /// Seconds since 1970.
    pub saved_at: u64,
    /// The whole desktop's size (all monitors) when it was saved.
    pub width: i32,
    pub height: i32,
    pub icons: Layout,
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// `# snapshot <saved_at> <width> <height>` then one `<hex> <x> <y>` per icon.
pub fn format(snapshots: &[Snapshot]) -> String {
    let mut out = String::new();
    for snapshot in snapshots {
        out.push_str(&format!("# snapshot {} {} {}\n", snapshot.saved_at, snapshot.width, snapshot.height));
        let mut icons: Vec<_> = snapshot.icons.iter().collect();
        icons.sort();
        for (id, (x, y)) in icons {
            out.push_str(&format!("{} {x} {y}\n", hex(id)));
        }
    }
    out
}

/// Reads what `format` wrote. Damaged lines are skipped, not fatal.
pub fn parse(text: &str) -> Vec<Snapshot> {
    let mut snapshots: Vec<Snapshot> = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if let ["#", "snapshot", saved, width, height] = parts.as_slice() {
            if let (Ok(saved_at), Ok(width), Ok(height)) = (saved.parse(), width.parse(), height.parse()) {
                snapshots.push(Snapshot { saved_at, width, height, icons: Layout::new() });
            }
            continue;
        }
        if let ([id, x, y], Some(last)) = (parts.as_slice(), snapshots.last_mut()) {
            if let (Some(id), Ok(x), Ok(y)) = (unhex(id), x.parse(), y.parse()) {
                last.icons.insert(id, (x, y));
            }
        }
    }
    snapshots.retain(|s| !s.icons.is_empty());
    snapshots
}

/// The newest arrangement saved at this desktop size.
pub fn latest_for(snapshots: &[Snapshot], width: i32, height: i32) -> Option<&Snapshot> {
    snapshots.iter().rev().find(|s| s.width == width && s.height == height)
}

/// Adds a snapshot unless it's the same as the newest one for its size.
/// Keeps at most `KEEP`. Returns whether anything changed.
pub fn add(snapshots: &mut Vec<Snapshot>, snapshot: Snapshot) -> bool {
    if snapshot.icons.is_empty() {
        return false;
    }
    if latest_for(snapshots, snapshot.width, snapshot.height).is_some_and(|last| last.icons == snapshot.icons) {
        return false;
    }
    snapshots.push(snapshot);
    while snapshots.len() > KEEP {
        snapshots.remove(0);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(at: u64, w: i32, icons: &[(&[u8], i32, i32)]) -> Snapshot {
        Snapshot {
            saved_at: at,
            width: w,
            height: 1440,
            icons: icons.iter().map(|(id, x, y)| (id.to_vec(), (*x, *y))).collect(),
        }
    }

    #[test]
    fn hex_round_trip() {
        let bytes = vec![0u8, 1, 0x7f, 0x80, 0xff, 0x14];
        assert_eq!(unhex(&hex(&bytes)), Some(bytes));
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
    }

    #[test]
    fn file_round_trip_and_damage() {
        let list = vec![snap(10, 2560, &[(b"a\0", 5, 6), (b"bb", -20, 300)]), snap(20, 1920, &[(b"c", 1, 2)])];
        let text = format(&list);
        assert_eq!(parse(&text), list);
        let damaged = format!("garbage\n{text}zz 1 2\n6161 x 3\n# snapshot nope\n");
        assert_eq!(parse(&damaged), list);
    }

    #[test]
    fn add_skips_repeats_and_keeps_the_newest() {
        let mut list = Vec::new();
        assert!(add(&mut list, snap(1, 2560, &[(b"a", 1, 1)])));
        assert!(!add(&mut list, snap(2, 2560, &[(b"a", 1, 1)])), "same arrangement, same size");
        assert!(add(&mut list, snap(3, 1920, &[(b"a", 1, 1)])), "other size");
        assert!(add(&mut list, snap(4, 2560, &[(b"a", 9, 9)])));
        assert_eq!(latest_for(&list, 2560, 1440).unwrap().saved_at, 4);
        assert_eq!(latest_for(&list, 1920, 1440).unwrap().saved_at, 3);
        assert!(latest_for(&list, 1280, 1440).is_none());
        for i in 0..20 {
            add(&mut list, snap(100 + i, 2560, &[(b"a", i as i32, 0)]));
        }
        assert_eq!(list.len(), KEEP);
        assert_eq!(list.last().unwrap().saved_at, 119);
        assert!(!add(&mut list, snap(200, 2560, &[])), "empty is never saved");
    }
}
