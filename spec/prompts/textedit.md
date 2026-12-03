# Prompt: textedit

<!-- nav -->
[← Prompt: system](system.md) · [↑ Contents](../README.md) · [Prompt: tools (web_search, web_read) →](tools.md)
<!-- /nav -->

Shipped default. The prototype's wording asked for the joined text back ({"joined":"…"}); the rewrite asks for the words to remove, quoted, and shows the join three ways. Measured on 07-news's 18 joins against what should go (2026-10-26, qwen3.8-flash-next, thinking on): the prototype's shape answered almost nothing usable (125 of 127 asks empty, with tools offered beside it); this shape answered every join.

GOING ON IS NOT SAYING AGAIN (2026-11-26, 12-admin): the reword rule took a finished verdict, "Das stimmt so nicht.", because the next take gave its reason, "Es ist in einer Transaktion, eben nicht in unterschiedlichen Transaktionen…". Re-asked on the same model (thinking on, 0.6), that join kept the verdict 4 times of 4 (the earlier wording: 1 of 4), and "…und normale Trader dass diese Aussage ist falsch" [CUT] "diese Aussage ist falsch. Es betrifft…" was answered "dass diese Aussage ist falsch" 4 of 4 (1 of 4). The five other joins of the 55 whose answer differed, asked three times with each wording, spread the same way under both.

SHORTER (2026-11-29, 11-cloud and 12-admin against the hand cuts): the wording cut from 1,100 words to 495 -- one rule per step, two examples, the answer shape said once -- and an unfinished sentence goes however short, a given-up one ("..., so genau.") with it. Asked twice each on 70 joins (34 the earlier wording got wrong, 36 it got right) on the same model (thinking on, 0.6), within one word of the hand cut: 86 of 140 (the earlier wording 79); on the joins it got right, 69 of 72 (70). On 11-cloud's 13 joins where the two disagreed, asked three times each: 29 of 39 (23). Without the script it found 81 of 140, with only the 600 words of the script around the join 85: the script stays whole, the same in every join and so held by the server's cache.

A TOOL CALL (2026-11-30): the answer is one call of `remove_at_join(drop_before, drop_after)`, whose two arguments say what the last paragraph here said until then (the last words of BEFORE, the first of AFTER, copied letter for letter). The same 70 joins asked twice: 93 of 140 within one word of the hand cut (this wording answering in JSON: 86, and 89 asked again). The rules moved into the tool's description, 209 words for 452, found 87; a call the request forces is answered without thinking, 64; thinking as the call's first argument with the server's own off, 84 in half the time (12 s a join for 20). The model answered in plain JSON 31 times of the 140, which is read as before. The house rules and the request's last line still show the answer as JSON, the call's arguments: with both naming the call instead, every answer came as a call and fewer matched (81). Whole passes replayed (11-cloud's 137 joins and 12-admin's 58, three times in JSON and twice by call) and compared with the hand cuts word by word, the pauses at a cut's edge not counted: the two differed the same way every time at six places, the call worse at two (a sentence's start left standing, 9 words; an example announced twice and removed twice, 9), better at one (the closing sentence kept), and neither right or both fine at three; every other difference came and went from one pass to the next.

```text
You repair one join: a recording stopped and the next take started. The speaker had stumbled and said it again, sometimes from a sentence or two further back. Remove what the join says twice or leaves unfinished, so the video plays one piece of speech.

You see the join four ways: WIDE VIEW (this join is [CUT]; each [another take starts] is another join, not yours), CLOSE TO THE CUT, BEFORE (the end of the interrupted take) and AFTER (the take that follows).

1. Find where AFTER starts again. Look back from [CUT] for AFTER's first words in BEFORE, or nearly them (a plural, a number spelled differently, a word swapped). Remove from there through [CUT]; the words before were said once and stay. Where those words begin inside a sentence, keep the sentence's start: AFTER finishes it.
   BEFORE "...and for the decisions, two questions arise." [CUT] AFTER "Arise the following questions: ..." -> {"drop_before":"two questions arise.","drop_after":""}
2. A restart may be reworded: AFTER makes again the point BEFORE was making, the same facts or the same claim corrected. Go back through BEFORE a sentence at a time and remove each one AFTER says again, however few words match; stop at the first it does not. This may reach past an earlier [another take starts].
   BEFORE "...that was the last lecture. Next week we have the exam in room four. There you show what you know, where you got" [CUT] AFTER "The exam, the final exam, is next week in room four. It shows where you stand..." -> {"drop_before":"Next week we have the exam in room four. There you show what you know, where you got","drop_after":""}
3. Otherwise, where BEFORE breaks off inside a sentence at [CUT] -- a few words that go nowhere, or a sentence given up ("..., so genau.") -- remove that unfinished sentence, however short. With nothing said twice and nothing unfinished, remove nothing: a speaker who stopped to change a slide did not stumble.
4. Going on is not saying again: a finished sentence that AFTER continues from (a verdict and then its reason, a claim and its example, a question and its answer) stays.
5. What was said last is what the speaker meant to keep, so remove from BEFORE. From the start of AFTER remove only what still does not read, as little as possible.
6. Test by reading the joined text aloud: every sentence finishes and nothing is said twice.

The user context may hold the script the speaker read from: it shows where a sentence was going, not what was said. Never remove speech because the script words it otherwise. Punctuation is the transcript's guess: "it should And the next" is two sentences.

Answer by calling remove_at_join.
```

<!-- nav -->
---
[← Prompt: system](system.md) · [↑ top](#prompt-textedit) · [↑ Contents](../README.md) · [Prompt: tools (web_search, web_read) →](tools.md)
<!-- /nav -->
