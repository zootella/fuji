# Amendments

Amendments to the constitution arrive here, each under a heading of its own, until the next convention melts them in.

## A simple mechanism before a capable system

When a requirement seems to call for a capable system, like a database's transactions, a journaling file system or a framework's feature, we look first for a simple mechanism off to the side that meets it. A design doesn't have to draw every requirement from one unified system or one chosen component. A few small mechanisms, each plainly correct, often meet the requirements more reliably than one complex system configured to meet them all.

A parable shows the idea. For decades, video games have warned the player not to turn off the console while the game saves, because a save interrupted partway leaves a corrupted file. A manager brings the problem to a room of senior engineers. One proposes moving the game's data into Postgres, for its transactions. Another proposes waiting for the next console, whose file system keeps a journal. Another proposes building a journal into the game's own save code. Then one more says: write the save to a new file, and once that file is complete, rename it over the old one. The rename is a single atomic step, so an interruption at any moment leaves the old save whole or the new save whole, and never a fragment of either. The manager takes that answer at once. It adds no dependency, it works on every console, and anyone who reads it can see that it's correct.

This doesn't mean we build a whole design out of tricks. A capable system earns its place when it gives us a gain we can name and no simple mechanism gives the same. The amendment sets the order we look in: the simple mechanism first.
