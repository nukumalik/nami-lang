# Security Policy

## Supported Versions

Only the latest patch release of the current minor series is actively supported with security fixes.

| Version | Supported |
| :--- | :--- |
| `1.0.x` (latest) | Yes |
| `< 1.0.0` | No |

## Reporting a Vulnerability

If you discover a security vulnerability in **Nami**—including compiler/runtime memory safety issues (UAF, double-free, buffer overflow, ARC bugs), `std/http` request handling/CRLF/DoS flaws, `std/json` parser issues, `std/regex` issues, or `extern "C"` boundary bugs—**please do not open a public issue**.

Instead, please report it privately via **GitHub Security Advisories** (the *Report a vulnerability* button in the repository's **Security** tab), or contact the maintainer directly.

Please include:
1. A clear description of the vulnerability and its impact.
2. Nami version (`nami --version`), OS, and C compiler version.
3. A minimal reproducible `.nm` snippet or test case.
4. Any relevant output from `-DNAMI_ARC_DEBUG`, **ASan**, or **UBSan**.

We will acknowledge receipt as soon as possible and coordinate a fix before public disclosure.
