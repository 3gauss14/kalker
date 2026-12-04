# Preparing for a standalone repository

This project currently lives in the fork. The project is not migrated, renamed
in a registry, or published to a store by the changes in this branch.

1. Choose the public repository, display name, executable/package IDs and domains.
2. Keep the existing Git history and retain the upstream [MIT license](../LICENSE)
   and attribution to [PaddiM8/kalker](https://github.com/PaddiM8/kalker).
3. Review references in Cargo manifests, web and mobile package metadata, release
   repository guards, documentation, package-manager templates, and issue links.
4. Choose whether the independent release can replace an upstream installation.
   For side-by-side support, use distinct installer/update identities,
   configuration directories, registry package IDs and Android package IDs.
   Do not reuse upstream signing identities or claim ownership of upstream packages.
5. Assign stable publisher signing identities and test update and rollback on
   clean Windows, Linux and macOS installations. Verify release checksums and
   provenance from an independent trusted source.
6. Import and verify any migration of configuration, sessions, saved scripts and
   user locale. Do not copy users' private data into the repository.
7. Run the existing native/WASM/browser tests and compare published builds to
   the final fork baseline before making the first public release.
8. Only after the new endpoint is live, add a pointer in the old fork and update
   installation instructions. Link to the exact release and its verified artifacts.

Do not use the project name or a proposed package ID as evidence that a
registry entry exists. Standalone publishing is a separate release decision.
