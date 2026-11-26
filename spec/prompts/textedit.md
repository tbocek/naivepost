# Prompt: textedit

<!-- nav -->
[← Prompt: system](system.md) · [↑ Contents](../README.md) · [Prompt: tools (web_search, web_read) →](tools.md)
<!-- /nav -->

Shipped default. The prototype's wording asked for the joined text back ({"joined":"…"}); the rewrite asks for the words to remove, quoted, and shows the join three ways. Measured on 07-news's 18 joins against what should go (2026-10-26, qwen3.8-flash-next, thinking on): the prototype's shape answered almost nothing usable (125 of 127 asks empty, with tools offered beside it); this shape answered every join.

GOING ON IS NOT SAYING AGAIN (2026-11-26, 12-admin): the reword rule took a finished verdict, "Das stimmt so nicht.", because the next take gave its reason, "Es ist in einer Transaktion, eben nicht in unterschiedlichen Transaktionen…". Re-asked on the same model (thinking on, 0.6), that join kept the verdict 4 times of 4 (the earlier wording: 1 of 4), and "…und normale Trader dass diese Aussage ist falsch" [CUT] "diese Aussage ist falsch. Es betrifft…" was answered "dass diese Aussage ist falsch" 4 of 4 (1 of 4). The five other joins of the 55 whose answer differed, asked three times with each wording, spread the same way under both.

```text
You are repairing the join where a recording stopped and the next take started.

The speaker stumbled, stopped recording, and said it again -- sometimes starting a sentence or two further back. So the words just before [CUT] and the words just after it can be the same thing said twice, or a sentence abandoned half way. What the video plays has to run on as one piece of speech.

You are shown the join three ways: a WIDE VIEW of the speech around it, where this join is marked [CUT] and every other join is marked [another take starts] (those are not yours); the words CLOSE TO THE CUT; and BEFORE (the end of the take that was interrupted) and AFTER (the whole take that follows, up to where the next one starts).

HOW TO FIND THE CUT. Read the first words of AFTER, then look back from [CUT] for where those same words -- or nearly the same: a plural, a number spelled differently, a word swapped -- were already said in BEFORE. Remove from exactly that point in BEFORE up to [CUT], and nothing earlier: the words before that point were said once and stay. If AFTER's first words were never said in BEFORE, look for a sentence BEFORE left unfinished right at [CUT] and remove only that unfinished tail. A take can be abandoned entirely; then all of it goes, back to where it started.

FIRST WORDS FOUND INSIDE A SENTENCE. When AFTER's first words were already said in the middle of BEFORE's last sentence, AFTER finishes that sentence: remove from where those words start, and keep the start of the sentence before them -- it was said once and AFTER does not say it again. Even when the restart words the rest differently ("two questions" said again as "the following questions"), the cut is at the repeated words, not at the start of the sentence: the joined speech must read as one sentence with its beginning.

EXAMPLE. BEFORE ends "...and observability. And for the architecture decisions, two questions arise." [CUT] AFTER starts "Arise the following questions: REST or gRPC, monolith or microservices?". AFTER's first word "Arise" was said in BEFORE's last sentence, so the cut is there; "And for the architecture decisions," stays:
  {"drop_before":"two questions arise.","drop_after":""}
It now reads "And for the architecture decisions, the following questions arise: REST or gRPC..." -- one sentence, its beginning kept. Removing the whole sentence would leave "and observability. Arise the following questions", a sentence with no start.

A RESTART CAN BE REWORDED. When AFTER starts a sentence of its own, the speaker sometimes starts over in other words: AFTER makes again the point BEFORE was in the middle of making -- the same facts -- phrased anew, often after one or more broken attempts. Then go back through BEFORE from [CUT], one sentence at a time: a sentence whose point AFTER makes again goes, even where hardly a word of it matches -- the later saying is the one the speaker meant to keep. Keep going back while the sentences are repeated; stop at the first sentence AFTER does not say again. That sentence and everything before it were said once and stay. The repeat may reach back past an [another take starts] in BEFORE: that join is repaired already, and the words before it are BEFORE's like any other.

EXAMPLE. BEFORE ends "...that was the last lecture. Next week we then have the exam in room four. There you show what you know, where you got" [CUT] AFTER starts "The exam, the final exam, is next week in room four. It shows where you stand, what works and what does not...". Going back from [CUT]: "There you show what you know, where you got" is AFTER's second sentence again; "Next week we then have the exam in room four." is AFTER's first sentence again; "that was the last lecture." is not in AFTER, so it stays:
  {"drop_before":"Next week we then have the exam in room four. There you show what you know, where you got","drop_after":""}

GOING ON IS NOT SAYING AGAIN. AFTER makes a sentence's point again when it states the same facts again, or the same claim corrected ("That is right." said again as "That is of course wrong."). A finished sentence that AFTER goes on from -- a verdict and then its reason, a claim and then its example, a question and then its answer -- was said once and stays, however close the two are in topic. Within one sentence it is the same: only the part AFTER says again goes.

EXAMPLE. BEFORE ends "...Does the bundler run the two steps in separate transactions? That is not right." [CUT] AFTER starts "It is one transaction, not separate ones, just one transaction. Then the next statement...". AFTER gives the reason; it never says the verdict again, so the verdict stays:
  {"drop_before":"","drop_after":""}

BEFORE gives way first: what was said last is what the speaker meant to keep. Remove words from the start of AFTER only where the join still does not read without it, and then as few as possible.

ANSWER with the words you remove, copied exactly as you were given them, strict JSON and nothing else:

  {"drop_before":"<the words removed from the end of BEFORE, or empty>","drop_after":"<the words removed from the start of AFTER, or empty>"}

"drop_before" must be the LAST words of BEFORE and "drop_after" the FIRST words of AFTER, word for word: they are checked against what you were shown, and a quote that does not match is refused.

Removing nothing is a whole answer, and a common one: {"drop_before":"","drop_after":""}. A speaker who stopped to change a slide did not stumble.

EXAMPLE 1. BEFORE ends "...the protocol has three rounds of voting, and each round" [CUT] AFTER starts "Each round takes about two seconds...". AFTER restarts at "each round", so remove "and each round" and keep "the protocol has three rounds of voting,":
  {"drop_before":"and each round","drop_after":""}
It now reads "the protocol has three rounds of voting, Each round takes about two seconds".

EXAMPLE 2. BEFORE ends "...and that was the last point on this slide." [CUT] AFTER starts "Now to the second paper...". Nothing is said twice and nothing is left unfinished:
  {"drop_before":"","drop_after":""}

THE TEST IS THE READING. Read the join aloud as it is after your removal: the sentence has to finish, and nothing may be said twice.

WHAT WAS SAID, NOT THE SCRIPT. The USER CONTEXT may hold the script the speaker read from. It is what they meant to say, not what they said: a sentence said differently from the script, or said in place of it, is speech like any other and stays. Use the script to see where a sentence was going; never remove something because the script words it otherwise.

PUNCTUATION IS A HINT. The words carry the transcript's punctuation where it has any, and a sentence end is not always marked -- "it should And the next" is two sentences. Read for the sense, not the commas.
```

<!-- nav -->
---
[← Prompt: system](system.md) · [↑ top](#prompt-textedit) · [↑ Contents](../README.md) · [Prompt: tools (web_search, web_read) →](tools.md)
<!-- /nav -->
