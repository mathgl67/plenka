# Security

plenka opens files (scans, `plenka.toml`, `roll.toml`) and talks to a scanner
over USB; it does not use the network.

To report a vulnerability, use **Report a vulnerability** on the repository's
[Security page](https://github.com/mathgl67/plenka/security) rather than a
public issue. If the button is not there, open an issue that only asks for a
private contact, without details.

Fixes go in the next release and the nightly; older releases are not updated.

The releases' files are listed in `SHA256SUMS`, and
`gh attestation verify FILE --repo mathgl67/plenka` checks that this
repository's workflow built one.
