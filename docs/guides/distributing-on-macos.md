# Distributing a command-line tool on macOS

`bazz build` gives you an executable that runs without `bazz`
([spec chapter 20](../../spec/20-building-programs.md)). It does not sign
it, and it does not send it to Apple. This is on purpose: .NET leaves
signing to the platform tools too, because the certificate belongs to you,
not to the compiler, and the rules of each platform change on their own
schedule.

On your own Mac, the executable runs as it is. When you send it to other
people, macOS checks two things before it lets them run a download:

- the file is **signed** with a certificate that Apple gave you, so the
  system knows who made it and that nobody changed it;
- Apple has **notarized** it: you sent it to Apple, whose scanner found
  nothing wrong, and Apple recorded that.

Without them, Gatekeeper, the part of macOS that vets downloads, refuses
the file. Two Apple commands do both. You need an Apple Developer account
and a "Developer ID Application" certificate in your keychain.

## 1. Build

```text
$ bazz build --release tool.bazz -o tool
```

## 2. Sign

```text
$ codesign --force --options runtime --timestamp \
    --sign "Developer ID Application: Your Name (TEAMID)" tool
$ codesign --verify --verbose tool
```

`--options runtime` turns on the hardened runtime, which notarization
requires. `--timestamp` asks Apple's server for a trusted time, so the
signature stays valid after the certificate expires.

## 3. Notarize

Store your credentials once, in a keychain profile:

```text
$ xcrun notarytool store-credentials "notary-profile" \
    --apple-id you@example.com --team-id TEAMID
```

A bare executable cannot be sent as it is: put it in a zip first.

```text
$ ditto -c -k --keepParent tool tool.zip
$ xcrun notarytool submit tool.zip --keychain-profile "notary-profile" --wait
```

`--wait` stops until Apple answers `Accepted` or `Invalid`; for `Invalid`,
`xcrun notarytool log <submission-id> --keychain-profile "notary-profile"`
says why.

## 4. Send it

Send `tool.zip`. `stapler` cannot attach the notarization ticket to a bare
executable, only to an app, a disk image or an installer package, so the
first run on another Mac asks Apple's servers whether the file is
notarized, which needs the network. If your people work offline, put the
tool in a disk image (`hdiutil create`), notarize that, and run
`xcrun stapler staple` on it.
