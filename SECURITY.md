# Reporting a security issue

Open a private report through the repository’s [Security tab](https://github.com/cy41/pinrefs-rs/security). If private reporting is unavailable, open an issue asking for a private contact. In the public issue, include the affected release and leave reproduction details for the private report.

In the private report, include your operating system, Pinrefs version, installation method, observed impact, and a small example built from synthetic data. Keep credentials, browser cookies, private links, and third-party images out of the report.

## Using Pinrefs safely

- Download packages from the [GitHub Releases page](https://github.com/cy41/pinrefs-rs/releases) and compare their hashes against `SHA256SUMS`.
- Pinrefs fetches guest-visible content and needs no browser cookies. Galleries open offline. Clicking a source link opens an external page.
- Save each selection in a dedicated directory you control. Keep shared, writable directories out of your save and resume workflows.
