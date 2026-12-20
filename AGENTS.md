# JMS Project Practices

- Dev-only features (such as debug or tooling) do not need a tech design document
- Documents under `**/doc/vault` use a wiki format, and may contain [[references]] to other documents in the vault. These are written by humans only.
  - Tech design documents are found under `**/doc/vault/jms/Tech Design` as *.md files.
- Changes should usually only be to code, build configuration files, and agent configuration, skills, and memory. Changes to game assets or docs are not welcome.
- No need to do git operations such as checkout, commit, or push. This is handled manually.
- Features only found under the dev config do not need tests. Tests will only be run on the normal config. 
- Avoid leaving integration tests that rely on assets outside the executable. These should be deleted once the task is over.
- Always think and reason in English, whatever the input language.
