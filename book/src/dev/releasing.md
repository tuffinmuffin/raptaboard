# Releasing

A release is a version number, a changelog section, and a tag. GitHub Actions does the rest.

## Make a release

1. **Bump the version** in the workspace `Cargo.toml` (`[workspace.package] version`), and run
   `cargo build` so `Cargo.lock` follows, then build `plugins/` too, as its own `Cargo.lock` names
   two of raptaboard's crates.
2. **Write its changelog section** in `CHANGELOG.md`: a `## x.y.z` heading with what's in it for
   users, short, not every pull request. During development it's `## x.y.z (not released yet)`;
   take that off.
3. **Merge** both in a pull request.
4. **Tag `main`** and push the tag:

   ```sh
   git checkout main && git pull
   git tag v0.5.0
   git push origin v0.5.0
   ```

The **Release** workflow (`.github/workflows/release.yml`) then:

- builds the packages on Windows, macOS and Linux (`scripts/package.py`);
- checks the tag matches the version in `Cargo.toml`, and stops if it doesn't;
- writes the release notes from the changelog section and a table of downloads
  (`scripts/release_notes.py`), and a `SHA256SUMS.txt` of every file;
- publishes the GitHub Release, which becomes the README's download.

| File | What it is |
| --- | --- |
| `raptaboard-x.y.z-windows-x64-setup.exe` | Windows installer, per user, no admin needed |
| `raptaboard-x.y.z-windows-x64.zip` | Windows portable: unzip anywhere, keeps its settings beside it |
| `raptaboard-x.y.z-macos-arm64.zip` | macOS app, Apple Silicon |
| `raptaboard-x.y.z-linux-x64.tar.gz` | Linux, with `install.sh` to add it to the menu |
| `…-debug.zip` | Debug info for decoding crash reports; not needed to run raptaboard |

Packages aren't code-signed, except through the Microsoft Store (below). The release notes say how
to get past each system's warning.

## Trying a release first

A tag with a suffix, such as `v0.5.0-rc.1`, publishes a **prerelease**: the same packages, not
marked as the latest, so the README's download skips it. Use one to try the packages or the release
process, then delete it (the command is below).

Scan the Windows installer with Microsoft Defender, too. It isn't signed, so a small change to
`packaging/windows/raptaboard.iss` can be enough for Defender to call it a trojan by mistake:

```powershell
& "$env:ProgramFiles\Windows Defender\MpCmdRun.exe" -Scan -ScanType 3 -DisableRemediation -File C:\full\path\to\setup.exe
```

To delete the prerelease:

```sh
gh release delete v0.5.0-rc.1 --cleanup-tag
```

You don't need a tag just to try the newest code: every push to `main` builds the packages too,
kept as workflow artifacts for 14 days (Actions → Release → the run → Artifacts). Pull requests
that change packaging files build them as well.

## The Microsoft Store

The Windows build also makes an **MSIX** for the Microsoft Store, in its own `store-msix` artifact on
the workflow run (never on the GitHub Release). The Store signs it.

Each version tag sends it to the Store by itself, after the GitHub Release: the **store** job
(`.github/workflows/store.yml`) copies the last published submission, puts in the new package and
the version's changelog as "What's new", and submits it. Microsoft then certifies it, which can take
a few days, and emails you the result. A prerelease tag doesn't go to the Store.

To send a tag again, run **Microsoft Store** under Actions with the tag and **draft** off. The tag's build
must be less than 14 days old. With **draft** on, it only tests the sign-in and upload: Partner Center goes on
showing the old package and listing until the job submits, so never submit that draft in Partner Center.

- It replaces any draft in Partner Center, so don't edit one there and then run it.
- It keeps the screenshots and the rest of the listing. When the screenshots changed (`media/store/`, made
  by `record_store_screenshots`), change them in Partner Center after the update is published.

### Setting it up

Once, by the owner of the Partner Center account. The job signs in as this repository, so there's no
password or secret to keep. Until the variables in step 4 exist, the job is skipped.
Its GitHub environment, `microsoft-store`, allows only `main` and version tags.

1. In [Partner Center](https://partner.microsoft.com/dashboard), under **Account settings → Tenants**, link a Microsoft
   Entra directory, or create one (free). You need to be its Global Administrator.
2. Under **Account settings → User management → Microsoft Entra applications**, add a new application with the
   role **Manager (Windows)**. Any name and reply address will do.
3. In the [Entra admin center](https://entra.microsoft.com), open that application under **App registrations**, then
   **Certificates & secrets → Federated credentials → Add credential → Other issuer**:

   | Field | Value |
   | --- | --- |
   | Issuer | `https://token.actions.githubusercontent.com` |
   | Subject identifier | `repo:tuffinmuffin@4080528/raptaboard@1458155978:environment:microsoft-store` |
   | Audience | `api://AzureADTokenExchange` |

4. Save the three IDs as variables of the repository. The seller ID is in Partner Center's **Account settings**; the other two
   are on the application's page in Entra:

   ```sh
   gh variable set STORE_TENANT_ID --body <Directory (tenant) ID>
   gh variable set STORE_CLIENT_ID --body <Application (client) ID>
   gh variable set STORE_SELLER_ID --body <Seller ID>
   ```

5. Run **Microsoft Store** with the newest tag and **draft** on, to test the sign-in and upload. Then run it with
   **draft** off to send that version, or wait for the next tag.

### Uploading by hand

1. Download `store-msix` from the tag's Release workflow run.
2. In Partner Center, start a new submission for raptaboard and upload the `.msix` under Packages.
3. Partner Center asks why raptaboard needs the restricted capability **runFullTrust**. The answer
   that was accepted: raptaboard is a Win32 desktop app packaged with the Desktop Bridge and needs
   runFullTrust to run; it connects to the robot on the local network, opens and saves files the
   user picks, and keeps settings in `~/.raptaboard`; no drivers, services or elevation; open source
   on GitHub.
4. Submit.

### What the Store accepts

The Store package holds `raptaboard.exe` only. A second, hidden program in the package
(`raptaboard-cli.exe`) was refused as a "headless app", so Store users get the command line from
GitHub. The listing's privacy policy is `PRIVACY.md` on `main`: update it in the same pull request
as anything that makes raptaboard connect somewhere new or store something new.

## Reading a crash report

A problem report has a `logs/….crash.txt` for each crash. The program people run has no function names in it, so the
file has only addresses. To get the names:

1. Look up the version, the commit and the system in the file.
2. On the same kind of system, get that release's program and its `…-debug.zip`. For a build of `main` they're
   in the workflow run's artifacts.
3. Put the debug file (`raptaboard.pdb`, `raptaboard.dSYM` or `raptaboard.dwp`) beside the program.
   On macOS, take the one for the processor the file names, and put it beside the program in
   `raptaboard.app/Contents/MacOS`.
4. Run `raptaboard read-crash <file>` with that program.

To try it, start raptaboard with the environment variable `RAPTABOARD_CRASH=1`: it crashes 2 s after its window
opens.

## Content packs

The official content packs (sounds, plugins) are released from their own repository,
[raptaboard-content](https://github.com/tuffinmuffin/raptaboard-content), by pushing a tag `vN`
there. Its workflow builds the packs and a signed catalog. raptaboard picks up the newest catalog
by itself, so packs can be updated without a raptaboard release.
