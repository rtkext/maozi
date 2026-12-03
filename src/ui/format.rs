use glaza_yazi::Entry;

pub(crate) fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes}B");
    }
    let units = ["K", "M", "G", "T"];
    let mut val = bytes as f64 / 1024.0;
    let mut u = 0usize;
    while val >= 1024.0 && u < units.len() - 1 {
        val /= 1024.0;
        u += 1;
    }
    if val >= 10.0 {
        format!("{}{}", val.round() as u64, units[u])
    } else {
        format!("{val:.1}{}", units[u])
    }
}

pub(crate) fn format_time(secs: f64) -> String {
    let s = secs as i64;
    if s <= 0 {
        return String::new();
    }
    let mins = s.div_euclid(60);
    let hours = mins.div_euclid(60).rem_euclid(24);
    let m = mins.rem_euclid(60);
    let days = s.div_euclid(86400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let _yr = y + i64::from(mo <= 2);
    format!("{mo:02}-{d:02} {hours:02}:{m:02}")
}

pub(crate) fn format_linemode(entry: &Entry, mode: &str) -> String {
    match mode {
        "none" => String::new(),
        "mtime" => entry.mtime.map(format_time).unwrap_or_default(),
        "btime" => entry.btime.map(format_time).unwrap_or_default(),
        "permissions" => entry.perm.clone().unwrap_or_default(),
        "owner" => entry.owner.clone().unwrap_or_default(),
        _ => {
            if entry.dir {
                String::new()
            } else {
                format_size(entry.size)
            }
        }
    }
}

pub(crate) fn format_home_path(p: &str, home: Option<&str>) -> String {
    if let Some(h) = home
        && (p == h || p.starts_with(&format!("{h}/")))
    {
        return format!("~{}", &p[h.len()..]);
    }
    p.to_owned()
}

pub(crate) fn build_breadcrumbs(cwd: &str, home: Option<&str>) -> Vec<(String, String)> {
    let mut segs = Vec::new();
    if let Some(h) = home
        && (cwd == h || cwd.starts_with(&format!("{h}/")))
    {
        segs.push(("~".to_owned(), h.to_owned()));
        let mut acc = h.to_owned();
        for part in cwd[h.len()..].split('/').filter(|s| !s.is_empty()) {
            acc.push('/');
            acc.push_str(part);
            segs.push((part.to_owned(), acc.clone()));
        }
    } else {
        segs.push(("/".to_owned(), "/".to_owned()));
        let mut acc = String::new();
        for part in cwd.split('/').filter(|s| !s.is_empty()) {
            acc.push('/');
            acc.push_str(part);
            segs.push((part.to_owned(), acc.clone()));
        }
    }
    segs
}
