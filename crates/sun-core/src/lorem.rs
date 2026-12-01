const WORDS: [&str; 60] = [
    "lorem",
    "ipsum",
    "dolor",
    "sit",
    "amet",
    "consectetur",
    "adipiscing",
    "elit",
    "sed",
    "do",
    "eiusmod",
    "tempor",
    "incididunt",
    "ut",
    "labore",
    "et",
    "dolore",
    "magna",
    "aliqua",
    "enim",
    "ad",
    "minim",
    "veniam",
    "quis",
    "nostrud",
    "exercitation",
    "ullamco",
    "laboris",
    "nisi",
    "aliquip",
    "ex",
    "ea",
    "commodo",
    "consequat",
    "duis",
    "aute",
    "irure",
    "in",
    "reprehenderit",
    "voluptate",
    "velit",
    "esse",
    "cillum",
    "eu",
    "fugiat",
    "nulla",
    "pariatur",
    "excepteur",
    "sint",
    "occaecat",
    "cupidatat",
    "non",
    "proident",
    "sunt",
    "culpa",
    "qui",
    "officia",
    "deserunt",
    "mollit",
    "anim",
];

const OPENING: [&str; 18] = [
    "Lorem",
    "ipsum",
    "dolor",
    "sit",
    "amet",
    "consectetur",
    "adipiscing",
    "elit",
    "sed",
    "do",
    "eiusmod",
    "tempor",
    "incididunt",
    "ut",
    "labore",
    "et",
    "dolore",
    "magna",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Words,
    Sentences,
    Paragraphs,
}

impl Unit {
    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "word" | "words" | "kata" => Some(Unit::Words),
            "sentence" | "sentences" | "kalimat" => Some(Unit::Sentences),
            "paragraph" | "paragraphs" | "paragraf" => Some(Unit::Paragraphs),
            _ => None,
        }
    }
}

const MAX_WORDS: usize = 500;
const MAX_SENTENCE_WORDS: usize = 12;
const PARAGRAPH_SENTENCES: usize = 4;

pub fn parse_query(query: &str) -> Option<(usize, Unit)> {
    let mut parts = query.split_whitespace();
    let first = parts.next()?;
    if !first.eq_ignore_ascii_case("lorem") && !first.eq_ignore_ascii_case("ipsum") {
        return None;
    }
    let rest: Vec<&str> = parts.collect();
    match rest.as_slice() {
        [] => Some((1, Unit::Paragraphs)),
        [amount] => Unit::parse(amount).map(|unit| (1, unit)),
        [amount, unit] => {
            let value = amount.parse::<usize>().ok().filter(|n| *n > 0)?;
            Unit::parse(unit).map(|unit| (value, unit))
        }
        _ => None,
    }
}

pub fn generate(amount: usize, unit: Unit) -> String {
    match unit {
        Unit::Words => words(amount),
        Unit::Sentences => sentences(amount),
        Unit::Paragraphs => (0..amount
            .clamp(1, MAX_WORDS / (MAX_SENTENCE_WORDS * PARAGRAPH_SENTENCES)))
            .map(|_| sentences(PARAGRAPH_SENTENCES))
            .collect::<Vec<_>>()
            .join("\n\n"),
    }
}

pub fn evaluate(query: &str) -> Option<String> {
    let (amount, unit) = parse_query(query)?;
    Some(generate(amount, unit))
}

fn words(count: usize) -> String {
    let count = count.clamp(1, MAX_WORDS);
    let mut out: Vec<&str> = Vec::with_capacity(count);
    for (i, word) in OPENING.iter().enumerate().take(count) {
        out.push(word);
        let _ = i;
    }
    let mut index = 0;
    while out.len() < count {
        out.push(WORDS[index % WORDS.len()]);
        index += 1;
    }
    let mut text = out.join(" ");
    text.push('.');
    text
}

fn sentences(count: usize) -> String {
    let count = count.clamp(1, MAX_WORDS / MAX_SENTENCE_WORDS);
    let mut out = Vec::with_capacity(count);
    let mut cursor = 0usize;
    for i in 0..count {
        let len = 8 + (i % 5);
        let mut sentence: Vec<&str> = Vec::with_capacity(len);
        if i == 0 {
            for word in OPENING.iter().take(len.min(OPENING.len())) {
                sentence.push(word);
            }
            cursor = sentence.len();
        }
        while sentence.len() < len {
            sentence.push(WORDS[cursor % WORDS.len()]);
            cursor += 1;
        }
        let mut text = sentence.join(" ");
        text.push('.');
        let mut chars = text.chars();
        if let Some(first) = chars.next() {
            text = format!("{}{}", first.to_uppercase(), chars.as_str());
        }
        out.push(text);
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_the_supported_forms() {
        assert_eq!(parse_query("lorem"), Some((1, Unit::Paragraphs)));
        assert_eq!(parse_query("Lorem Ipsum"), None);
        assert_eq!(
            parse_query("lorem 3 paragraphs"),
            Some((3, Unit::Paragraphs))
        );
        assert_eq!(parse_query("lorem 5 sentences"), Some((5, Unit::Sentences)));
        assert_eq!(parse_query("lorem 20 words"), Some((20, Unit::Words)));
        assert_eq!(parse_query("lorem paragraphs"), Some((1, Unit::Paragraphs)));
    }

    #[test]
    fn rejects_other_queries_instead_of_guessing() {
        for query in [
            "lorem 0 words",
            "lorem abc words",
            "lorem 3 pages",
            "lorem 3 words extra",
            "hello 20 words",
            "",
            "   ",
        ] {
            assert!(parse_query(query).is_none(), "should reject {query:?}");
        }
    }

    #[test]
    fn word_count_is_exact_and_starts_with_the_classic_opening() {
        let text = generate(20, Unit::Words);
        assert_eq!(text.split_whitespace().count(), 20);
        assert!(text.starts_with("Lorem ipsum dolor sit amet"));
        assert!(text.ends_with('.'));
    }

    #[test]
    fn sentences_are_capitalised_and_terminated() {
        let text = generate(3, Unit::Sentences);
        assert_eq!(text.matches('.').count(), 3);
        assert!(text.starts_with("Lorem ipsum"));
        for sentence in text.split(". ").filter(|s| !s.trim().is_empty()) {
            let first = sentence.trim_start().chars().next().unwrap();
            assert!(
                first.is_uppercase(),
                "sentence should start uppercase: {sentence}"
            );
        }
    }

    #[test]
    fn paragraphs_are_separated_by_a_blank_line() {
        let text = generate(3, Unit::Paragraphs);
        assert_eq!(text.split("\n\n").count(), 3);
    }

    #[test]
    fn output_is_bounded_so_a_huge_request_cannot_stall_the_launcher() {
        for unit in [Unit::Words, Unit::Sentences, Unit::Paragraphs] {
            let text = generate(1_000, unit);
            assert!(text.split_whitespace().count() <= MAX_WORDS, "{unit:?}");
        }
    }

    #[test]
    fn repeated_requests_are_deterministic() {
        assert_eq!(generate(4, Unit::Sentences), generate(4, Unit::Sentences));
        assert_eq!(
            evaluate("lorem 2 paragraphs"),
            evaluate("lorem 2 paragraphs")
        );
    }

    #[test]
    fn maximum_integer_requests_are_bounded_for_every_unit() {
        for unit in [Unit::Words, Unit::Sentences, Unit::Paragraphs] {
            let text = generate(usize::MAX, unit);
            assert!(text.split_whitespace().count() <= MAX_WORDS);
            assert!(!text.is_empty());
        }
    }
}
