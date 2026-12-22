# JMS Project Practices

- Documents under `**/doc/vault` use a wiki format, and may contain [[references]] to other documents in the vault. These are written by humans only.
  - Tech design documents are found under `**/doc/vault/jms/Tech Design` as *.md files.
  - Always ignore the Private folder in the docs, certainly do not leave any references to it
- Dev-only features (such as debug or tooling) do not need a tech design document
- Changes should usually only be to code, build configuration files, and agent configuration, skills, and memory. Changes to game assets or docs are not welcome.
- Features only found under the dev config do not need tests. Tests will only be run on the normal config. 
- Avoid leaving integration tests that rely on assets outside the executable. These should be deleted once the task is over.
