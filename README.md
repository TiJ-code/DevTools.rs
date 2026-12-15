# DevTools.rs

This is a collection of development tools written in Rust.

## Repository structure

Each independently releasable component is maintained in its own dedicated
branch:

- `versioning-api/master` - shared version parsing, validation, comparison, and
  formatting library
- `changelog-tool/master` - Rust port of ChangelogTool
- `versioning-tool/master` - Rust port of VersioningTool

The repository's `master` branch contains repository-wide files and shared
infrastructure. The tool branches depend on `versioning-api`, so all tools use
the same version semantics instead of maintaining separate parsers.

When practical, the components may also be developed together as a Cargo
workspace. They should remain separately releasable, with releases tagged on
their respective branches.

## Migration

This repository is the Rust port of the original
[ChangelogTool](https://github.com/TiJ-code/ChangelogTool) repository.

The existing Java-based tools are being migrated as separate Rust components:

- ChangelogTool
- VersioningTool

---

# License

All tools within this repository are licensed under [Apache-2.0](LICENSE).
