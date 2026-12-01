pub fn evaluate(query: &str) -> Option<String> {
    let q = query.trim();
    if q.len() < 2 {
        return None;
    }

    let value = meval::eval_str(q).ok()?;

    if !value.is_finite() {
        return None;
    }

    Some(format_value(value))
}

fn format_value(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 && v.abs() < 1e15 {
        return format!("{}", v.round() as i64);
    }
    let s = format!("{:.10}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}
