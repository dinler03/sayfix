English | [Türkçe](SECURITY.tr.md)

# Security policy

Sayfix opens PDF and Office files that may come from anyone, so reports about unsafe files are especially welcome.

## Supported versions

Only the latest released version gets security fixes.

## Reporting a vulnerability

Please do not describe a vulnerability in a public issue.

1. Open the [Security tab](https://github.com/dinler03/sayfix/security) of the repository and choose **Report a vulnerability**. Only the maintainer sees the report.
2. If that button is missing, open an issue that only asks for a private way to get in touch. Leave the details out.

Useful details:

- the Sayfix version (`sayfix --version`) and your operating system
- the steps that show the problem, and what an attacker could gain
- a small sample file, if one is needed. Create it for the report; do not send personal documents.

One person maintains the project in their free time, so there is no guaranteed response time. Please wait for a fix before you publish the details.

## What counts as a vulnerability

- a file that makes Sayfix run code, or read or write files it should not
- any network connection made by the application
- a forged or changed signature that is shown as valid
- redacted content that is still in the saved file
- a password that ends up in settings, history or logs
- an input file that is overwritten, or another file that is replaced without asking

A file that only makes Sayfix close or stop responding is a normal bug. You can open a public issue for it.

## Known limits

These are documented, so they do not need a report:

- Signature checks do not cover revocation (CRL/OCSP) or timestamps, because the application is offline.
- Retyping a line with Edit PDF leaves the old text hidden in the file. Use Redact to remove it.
- On Linux, printing writes a temporary copy of the PDF to the system's temporary folder and deletes it after it is sent to the printer. For a password-protected PDF, this copy is not encrypted.

Vulnerabilities in PDFium, Tesseract or another library should also be reported to that project. Tell us too if Sayfix needs an update. The rules for code changes are in [CONTRIBUTING.md](CONTRIBUTING.md#security-rules).
