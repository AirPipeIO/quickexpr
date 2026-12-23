# Security

Please report a vulnerability privately, with "Report a vulnerability" on this repository's Security
tab, and not in an issue.

An expression, or a value, from someone you do not trust should never be able to:

- crash the process, overflow the stack or panic;
- take more memory than `MAX_BUILT_BYTES` allows for what it builds;
- turn a slot's value into part of the expression;
- reach anything outside the evaluation.

A way to do any of these is a vulnerability.
