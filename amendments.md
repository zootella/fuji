# Amendments

Amendments to the constitution arrive here, each under a heading of its own, until the next convention melts them in.

## A simple mechanism before a capable system

When a requirement seems to call for a capable system, like a database's transactions, a journaling file system or a framework's feature, we look first for a simple mechanism off to the side that meets it. A design doesn't have to draw every requirement from one unified system or one chosen component. A few small mechanisms, each plainly correct, often meet the requirements more reliably than one complex system configured to meet them all.

A parable shows the idea. For decades, video games have warned the player not to turn off the console while the game saves, because a save interrupted partway leaves a corrupted file. A manager brings the problem to a room of senior engineers. One proposes moving the game's data into Postgres, for its transactions. Another proposes waiting for the next console, whose file system keeps a journal. Another proposes building a journal into the game's own save code. Then one more says: write the save to a new file, and once that file is complete, rename it over the old one. The rename is a single atomic step, so an interruption at any moment leaves the old save whole or the new save whole, and never a fragment of either. The manager takes that answer at once. It adds no dependency, it works on every console, and anyone who reads it can see that it's correct.

This doesn't mean we build a whole design out of tricks. A capable system earns its place when it gives us a gain we can name and no simple mechanism gives the same. The amendment sets the order we look in: the simple mechanism first.

## How to write a commit message

This amendment takes the place of what the constitution's section on commits says about writing a message. Who commits and when stay as the constitution has them: the developer makes every commit, and Claude says when it's time for one and drafts the message.

**A message describes the software at this commit, in the present tense.** A reader who checks out the commit gets a certain Fuji, and the message says what is true of that Fuji, the way a comment says what is true of the code beneath it. It has a comment's tense and a comment's tone, about the part of Fuji the change set concerns, and it says the things that are most newly true. The diff is where a change is shown, and the diff shows it completely, so the message doesn't narrate one: what was removed, what a thing used to do, what it was called before.

- Bad: "Changed the search to rerun less often while an update is running, where before it reran every five seconds." Good: "While an update runs, Fuji asks the search again after ten times as long as the last answer took." The second is still true to a reader a year on, who never knew the five seconds.
- Bad: "Fixed a bug where closing a second window could stop the first window's update." Good: "Closing a window stops only the update that window started."

Describing the state is the default, and a default has exceptions. Sometimes the change is the clearest thing to say: a file Fuji no longer reads, a name that became another, a fault whose cause is the point. Then the message says the change, in a sentence.

**What a message holds, in this order of importance.**

- **The code's new state.** What Fuji does at this commit that it didn't before: a behavior, a feature, a refactor's new arrangement. This comes first and takes most of the message.
- **Tests,** where writing them was a significant part of the change set. The message says what they hold the code to.
- **Comments, essays and documents,** only where they are the whole of the commit. A commit that changes code leaves them out, however much of the effort they were.
- **What is always true, never.** That the tests pass, that things are up to date, that the build is clean: these hold at every commit. If we ever had to commit while one of them didn't, the message would say so loudly, so a message that is silent about them has already told the reader they hold. The same goes for a line that names nothing, like "fixes and improvements". A sentence like that could go on any commit, and it tells the reader of this one nothing.

**Claude drafts the message from the diff,** so that a later reader of the log can find a commit by what it holds without opening it. Claude reads the whole uncommitted change set first and covers all of it, since the working tree now and then holds more than one task.

**The form.** The subject is one short line, capitalized, with no closing period. It is the commit's title, and it takes git's customary imperative, "Search the names beneath a folder", which keeps the log a neat stack of one line a commit. When the commit needs more than its subject can say, a blank line follows, and then a body of plain sentences, as long as the commit needs: complete and correct, and not padded.

**Handing it over.** The developer pastes the whole message, blank line included, inside one pair of double quotes after `git commit -m`. So the message quotes with single quotes, and leaves out backticks, dollar signs and exclamation points, which the shell would act on inside double quotes. Claude gives the message at the end of its response as a markdown blockquote, which the terminal draws with a line down its left side, so the whole message reads as one block to copy: 📌 and the subject on the first line, and below it, after a blank line, the body when there is one. The developer copies from after the pushpin.
