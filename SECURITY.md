# Security

USBscape reads descriptors of devices that anyone can plug in, writes test files to drives and can read a whole disk when you start it as an administrator. Mistakes in these places matter.

## Report a problem

Use [private reporting](https://github.com/PiotrSmola/ProjektBezNazwy2/security/advisories/new) on GitHub, not a public issue. Say which version and system you use and how to repeat the problem. A device descriptor or a saved report that causes it is the best attachment.

You will get an answer, and credit in the changelog if you want it. Fixes go into the newest version, older ones are not repaired separately.

## What the program promises

- It never connects to the internet.
- It writes only to its own data folder and, during a test that you started, to a folder of its own on the drive you chose.
- It reads a raw disk only after you typed the name of the device. It never writes to one.
- It needs no administrator rights, except for that raw read.

Anything that breaks one of these promises is a security problem, even if nobody can profit from it.
