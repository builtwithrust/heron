# Changelog

The section of a version becomes the text of its release.

## [Unreleased]

## [0.0.1] - 2026-12-30

The first version.

- An SNMP monitor and trap receiver for Windows 10 and 11: polling, interface charts, OID walks and traps
  work; alerts, MIB files and discovery are not built yet. What it does is in the [README](https://github.com/builtwithrust/heron#readme).
- To use it, unpack the zip into a folder of its own and start `heron.exe`. There is no installer: settings and
  data stay next to the exe. It needs the WebView2 runtime, which Windows 11 has.
- Windows may warn about an unknown publisher: the exe has no code-signing certificate.
- Later versions arrive by themselves. About says how often it checks, and only downloads signed by the author are
  installed.
