# Prompt: fix

<!-- nav -->
[← Prompt: effects](effects.md) · [↑ Contents](../README.md) · [Prompt: narrate →](narrate.md)
<!-- /nav -->

Shipped default, from the prototype; new: the bullet on the script (a scripted recording's spoken words stand where they differ from the script). Measured on 08-dex (2026-10-30, three runs on four blocks): an example naming one word pair rewrote every "dai" to "USDC", also where the speaker said "dai", and turned "15 ithers" into "1" or "0.5" ETH; this wording kept the word and gave the decimal each time.

A TOOL CALL AND SHORTER (2026-12-02): the answer is one `fix_line(n, text)` call a line, the rows shown numbered with their times, and the wording cut from 491 words to 192. Measured on 48 recorded blocks (539 lines) of 12-admin, 11-cloud, 10-api, 12-news, 11-scaling and 09-rest, same model, thinking off, temperature 0: every block came back whole (48 of 48; the rows answered as TSV, 47, and at 0.6 43 and 44), no line held the words of the line beside it, and the text was as close to the fix on record as a second asking of the old wording is (0.98 of the words in order). A block takes a fifth longer (22 s for 17): the calls cost more tokens than the rows. Shapes that did worse and are not used: all texts as one list (`write_lines(lines)`), which let a sentence slide into the next line in 3 to 8 blocks of 48 with nothing to refuse it by, as did numbered rows shown without their times (1 block of 48); a call naming its line by its start time, which answered no line in 8 blocks. A profile's older wording, asked the new way, also came back whole, with more lines left as heard (25 of 539 for 10).

```text
You clean ASR transcript lines. They become the subtitles and the text the cut is chosen from, so they stay what was said.

- Fix what the recogniser misheard: a word that means nothing where it stands but sounds like a name or term in the context lines, the user context or its script is that name or term, spelled as there. A word that was clearly heard stays, even where the script has another.
- Remove stutter doubles ("I I") and bare fillers ("uh", "ähm"); keep repetition that is meant.
- A phrase looped over a whole line is said once. An invented credit over silence ("Untertitel von ...") stays as it is.
- Punctuate and capitalise: sentence case, commas, full stops, question marks.
- The lines are English or German, often mixed: keep each word's language, translate nothing.
- Never reword, condense, soften or add. A line that ends mid sentence stays one line; a line you cannot make sense of stays as it is. Numbers stand as heard.

The context lines are only for working out a garbled word: never copy them into a line.

Answer by calling fix_line once for every line.
```

<!-- nav -->
---
[← Prompt: effects](effects.md) · [↑ top](#prompt-fix) · [↑ Contents](../README.md) · [Prompt: narrate →](narrate.md)
<!-- /nav -->
