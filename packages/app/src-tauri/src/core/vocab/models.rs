use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct BookWord {
    pub lemma: String,
    #[serde(rename = "contextSentence")]
    pub context_sentence: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct WordGloss {
    pub lemma: String,
    pub gloss: String,
    pub level: Option<i64>,
}

#[derive(Deserialize, Debug)]
pub struct GlossInput {
    pub lemma: String,
    pub gloss: String,
    pub level: Option<i64>,
}
