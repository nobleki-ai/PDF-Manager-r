//! Turns the page lists people type ("1-3, 5, 8-end", "odd") into QPDF page ranges, and catches
//! mistakes first. Same rules as the Windows version.

fn is_all(text: &str) -> bool {
    text.trim().is_empty() || text.trim().eq_ignore_ascii_case("all")
}

fn read_page(text: &str, page_count: Option<u32>) -> Result<String, String> {
    let t = text.trim().to_ascii_lowercase();
    if t == "end" || t == "last" || t == "z" {
        return Ok("z".into());
    }
    let number: u32 = t.parse().map_err(|_| format!("Page {t} is too large."))?;
    if number < 1 {
        return Err("Page numbers start at 1.".into());
    }
    if let Some(count) = page_count {
        if number > count {
            let pages = if count == 1 { "1 page".to_string() } else { format!("{count} pages") };
            return Err(format!("There is no page {number}: that file has {pages}."));
        }
    }
    Ok(number.to_string())
}

/// The list in the form QPDF expects (such as "1-3,5,8-z"), or what is wrong with it.
pub fn parse(text: &str, page_count: Option<u32>) -> Result<String, String> {
    if is_all(text) {
        return Ok("1-z".into());
    }
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("odd") {
        return Ok("1-z:odd".into());
    }
    if trimmed.eq_ignore_ascii_case("even") {
        if page_count.is_some_and(|c| c < 2) {
            return Err("That file has no even pages.".into());
        }
        return Ok("1-z:even".into());
    }
    let mut parts = Vec::new();
    for token in trimmed.split([',', ';']) {
        if token.trim().is_empty() {
            continue;
        }
        let bad = || format!("\"{}\" isn't a page. Try something like 1-3, 5, 8-end, odd or even.", token.trim());
        let mut ends = token.splitn(2, '-');
        let first = ends.next().unwrap_or("").trim();
        let second = ends.next().map(|s| s.trim());
        let valid = |s: &str| !s.is_empty() && (s.chars().all(|c| c.is_ascii_digit()) || ["end", "last", "z"].contains(&s.to_ascii_lowercase().as_str()));
        if !valid(first) || second.is_some_and(|s| !valid(s)) {
            return Err(bad());
        }
        let a = read_page(first, page_count)?;
        match second {
            Some(s) => parts.push(format!("{a}-{}", read_page(s, page_count)?)),
            None => parts.push(a),
        }
    }
    if parts.is_empty() {
        return Err("Type the pages you want, for example 1-3, 5, 8-end.".into());
    }
    Ok(parts.join(","))
}

/// The page numbers a list picks, in order, for a PDF with the given number of pages.
pub fn expand(text: &str, page_count: u32) -> Option<Vec<u32>> {
    let range = parse(text, Some(page_count)).ok()?;
    if page_count < 1 {
        return None;
    }
    let (range, filter) = match range.split_once(':') {
        Some((r, f)) => (r.to_string(), Some(f.to_string())),
        None => (range, None),
    };
    let mut pages: Vec<u32> = Vec::new();
    for token in range.split(',') {
        let num = |s: &str| if s == "z" { page_count } else { s.parse().unwrap_or(1) };
        let mut ends = token.split('-');
        let first = num(ends.next().unwrap_or("1"));
        let last = ends.next().map(num).unwrap_or(first);
        if last >= first {
            pages.extend(first..=last);
        } else {
            pages.extend((last..=first).rev());
        }
    }
    match filter.as_deref() {
        Some("odd") => pages = pages.into_iter().enumerate().filter(|(i, _)| i % 2 == 0).map(|(_, p)| p).collect(),
        Some("even") => pages = pages.into_iter().enumerate().filter(|(i, _)| i % 2 == 1).map(|(_, p)| p).collect(),
        _ => {}
    }
    Some(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_like_the_windows_version() {
        assert_eq!(expand("1-3, 5, 8-end", 10).unwrap(), vec![1, 2, 3, 5, 8, 9, 10]);
        assert_eq!(expand("end-1", 4).unwrap(), vec![4, 3, 2, 1]);
        assert_eq!(expand("odd", 5).unwrap(), vec![1, 3, 5]);
        assert_eq!(expand("even", 5).unwrap(), vec![2, 4]);
        assert_eq!(expand("", 3).unwrap(), vec![1, 2, 3]);
        assert_eq!(expand("last", 7).unwrap(), vec![7]);
        assert_eq!(expand("6, 1-2", 6).unwrap(), vec![6, 1, 2]);
    }

    #[test]
    fn catches_mistakes() {
        assert!(expand("12", 10).is_none());
        assert!(expand("abc", 10).is_none());
        assert_eq!(parse("1-3, 5, 8-end", None).unwrap(), "1-3,5,8-z");
        assert!(parse("0", None).is_err());
    }
}
