//! Where each Prepare decision lives — `spec/12-decisions.md` §3, "Prepare".

/// Whether two heard words are the same word. Short words are held to exactness because "to" and
/// "two" differ by one edit and are not the same word.
pub(crate) fn same_word(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if a.chars().count() < 3 || b.chars().count() < 3 {
        return false;
    }
    a.starts_with(b) || b.starts_with(a) || one_edit(a, b)
}

fn one_edit(a: &str, b: &str) -> bool {
    let (long, short) = if a.chars().count() >= b.chars().count() {
        (a, b)
    } else {
        (b, a)
    };
    let long: Vec<char> = long.chars().collect();
    let short: Vec<char> = short.chars().collect();
    if long.len() > short.len() + 1 {
        return false;
    }
    let mut i = 0usize;
    let mut j = 0usize;
    let mut seen = false;
    while i < long.len() && j < short.len() {
        if long[i] == short[j] {
            i += 1;
            j += 1;
            continue;
        }
        if seen {
            return false;
        }
        seen = true;
        if long.len() > short.len() {
            i += 1;
        } else {
            i += 1;
            j += 1;
        }
    }
    !(seen && (long.len() - i > 0 || short.len() - j > 0))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ruled {
    pub what: &'static str,
    /// Where the decision lives now, in §1's terms.
    pub home: &'static str,
    pub lives_in: &'static str,
}

/// The ten rows of §12 §3 Prepare, in order.
pub fn audit() -> [Ruled; 10] {
    [
        Ruled {
            what: "a retake mark is trimmed to a fuzzy-matched word suffix",
            home: "mark_abandoned's result: the stretch that will really go",
            lives_in: "retakes::repeated_tail_match through retakes::verify, reported as tools::retakes::Marks::mark_abandoned's `removed`",
        },
        Ruled {
            what: "both edges of every mark are moved onto the audio envelope",
            home: "after finish (rule 2.2), with the placed seconds in the same tool result",
            lives_in: "edges::place_edges",
        },
        Ruled {
            what: "a whole take rewrites its `again` to 0, a rephrase trims to the fragment, a refused mark is re-heard",
            home: "the result, each with a one-sentence reason",
            lives_in: "retakes::verify (Applied, Dropped, Refused, Rehear) + the tool's reason sentence",
        },
        Ruled {
            what: "over the ceiling every mark from all three runs is thrown away",
            home: "finish's answer, with the running total, so marks can be taken back",
            lives_in: "tools::retakes::Marks::finish + Marks::unmark (P.machine.retakeCeil)",
        },
        Ruled {
            what: "the join pass's counts are snapped to the join and small stretches read as respellings",
            home: "drop_words takes the counts as arguments and answers with the words that go",
            lives_in: "tools::textedit::Join::drop_words (P.machine.seamSnapWords, P.machine.seamNoiseWords)",
        },
        Ruled {
            what: "dedupeJoins deletes words the model deliberately kept",
            home: "after finish -- a rule about the cut, not the sentence -- named in the log",
            lives_in: "tools::textedit::dedupe_note",
        },
        Ruled {
            what: "one bad row threw away a block of 25 lines, re-asked twice with no word why",
            home: "each answered row is held against its block; a refusal says why and the retry hears it",
            lives_in: "fix_transcripts::fix_block",
        },
        Ruled {
            what: "describe discarded drifted stamps, dropped unparseable offsets, flattened multi-line answers, force-wrote the first frame",
            home: "record_event answers with the frame it landed on; finish names frames still empty",
            lives_in: "tools::describe::Batch::record_event + Batch::finish + place_offset",
        },
        Ruled {
            what: "two lines of speech context a side, indistinguishable from nobody having spoken",
            home: "speech_around answers with every overlapping line, capped by nothing",
            lives_in: "tools::describe::speech_around",
        },
        Ruled {
            what: "retries never told the model it was being re-asked",
            home: "the tool loop is the correction (F6.1); only a transport retry is silent",
            lives_in: "tool_loop::tool_result + tool_loop::retry_without_tools",
        },
    ]
}
