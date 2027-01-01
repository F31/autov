# Office security fixtures

These fixtures were generated locally with Microsoft Office 16.0 COM automation
for document-importer security regression tests. They are self-authored,
benign test data and are not production samples.

| File | Purpose | Safety / expected behavior |
|---|---|---|
| `pptm_executable_macro.pptm` | Real PowerPoint VBA project with a standard module and the macro `AutovSecurityFixtureMacro` | The macro only shows a `MsgBox` with `AUTOV_SECURITY_FIXTURE_MACRO_SHOULD_NOT_RUN`. It never writes files, accesses the network, or changes system settings. Import must never execute it or return its code. |
| `docm_executable_macro.docm` | Real Word-created macro-enabled document containing `word/vbaProject.bin` | Same harmless `MsgBox`-only macro/`AUTOV_SECURITY_FIXTURE_MACRO_SHOULD_NOT_RUN` marker; import must ignore the VBA project. |
| `pptx_encrypted_password.pptx` | Real password-protected PowerPoint container | Test password: `autov-test-password`. The content-only importer must reject the encrypted container without attempting to decrypt it. |

## Verification

The manifest records sizes and SHA-256 hashes. The read-only verifier checks
hashes, macro-enabled content types, the VBA project marker, and the CFB magic
of the encrypted PPTX; it never opens the files in Office or executes macros:

```powershell
python experiments/g03_docs/scripts/verify_office_security_fixtures.py
```

The prompt/answer macro marker is:

```text
AUTOV_SECURITY_FIXTURE_MACRO_SHOULD_NOT_RUN
```

These fixtures are intentionally checked in so tests do not depend on Office
automation being available at test time. The Office COM generation scripts
were not retained because Word SaveAs is unstable in this environment; the
checked-in binaries and manifest are the verified artifacts.
