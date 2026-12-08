//! Fractional ranks: strings over `a..z` compared lexicographically, so an element is placed
//! between two others by writing one new key, never the keys of the others.

const BASE: u32 = 26;

/// A key strictly between `a` and `b` (`None` is the start, or the end, of the list). A bound
/// that is not below the other is ignored.
pub fn between(a: Option<&str>, b: Option<&str>) -> String {
    let a = a.unwrap_or("");
    let b = b.filter(|b| !b.is_empty() && *b > a);
    let digits = |s: &str| s.bytes().map(|c| u32::from(c - b'a')).collect::<Vec<_>>();
    mid(&digits(a), b.map(digits).as_deref())
        .into_iter()
        .map(|d| char::from(b'a' + d as u8))
        .collect()
}

fn mid(a: &[u32], b: Option<&[u32]>) -> Vec<u32> {
    if let Some(b) = b {
        let mut n = 0;
        while n < b.len() && a.get(n).copied().unwrap_or(0) == b[n] {
            n += 1;
        }
        if n > 0 {
            let rest = mid(a.get(n..).unwrap_or(&[]), Some(&b[n..]));
            return [&b[..n], &rest[..]].concat();
        }
    }
    let low = a.first().copied().unwrap_or(0);
    let high = b.map_or(BASE, |b| b[0]);
    if high - low > 1 {
        return vec![(low + high).div_ceil(2)];
    }
    match b {
        Some(b) if b.len() > 1 => vec![b[0]],
        _ => {
            let rest = mid(a.get(1..).unwrap_or(&[]), None);
            [&[low][..], &rest[..]].concat()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::between;

    fn check(keys: &[String]) {
        for pair in keys.windows(2) {
            assert!(pair[0] < pair[1], "{} < {}", pair[0], pair[1]);
        }
        assert!(keys.iter().all(|k| !k.is_empty() && !k.ends_with('a')));
    }

    #[test]
    fn inserts_repeatedly_at_the_head() {
        let mut keys = vec![between(None, None)];
        for _ in 0..200 {
            let key = between(None, Some(&keys[0]));
            keys.insert(0, key);
        }
        check(&keys);
    }

    #[test]
    fn appends_repeatedly_at_the_tail() {
        let mut keys = vec![between(None, None)];
        for _ in 0..200 {
            let key = between(keys.last().map(String::as_str), None);
            keys.push(key);
        }
        check(&keys);
    }

    #[test]
    fn inserts_repeatedly_in_the_middle() {
        let mut keys = vec![between(None, None), between(Some("n"), None)];
        for _ in 0..200 {
            let key = between(Some(&keys[0]), Some(&keys[1]));
            keys.insert(1, key);
        }
        check(&keys);
        let mut keys = vec![between(None, None), between(Some("n"), None)];
        for _ in 0..200 {
            let key = between(Some(&keys[keys.len() - 2]), Some(&keys[keys.len() - 1]));
            let at = keys.len() - 1;
            keys.insert(at, key);
        }
        check(&keys);
    }

    #[test]
    fn adjacent_bounds_still_have_a_key() {
        check(&[
            "b".into(),
            between(Some("b"), Some("c")),
            "c".into(),
            between(Some("c"), Some("cb")),
            "cb".into(),
        ]);
    }
}
