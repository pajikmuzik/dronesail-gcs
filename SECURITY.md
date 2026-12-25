# Security

## Report a security problem

**Please don't open a public issue.** Use [Report a vulnerability](https://github.com/pajikmuzik/dronesail-gcs/security/advisories/new) (the **Security** tab of this repository). Only you and the maintainers can read it.

Write what an attacker could do, how to repeat it, the app version and the operating system. Leave out real positions, keys and logs that aren't needed.

This is a small project without paid staff, so there is no promised time for an answer. Serious problems come first. You are told when it is fixed, and named in the notes if you like.

## What belongs here

- A vehicle, a link or a file (log, plan, parameters, map, firmware) that makes the app run code, read or overwrite other files, or crash
- Getting around a confirmation, a hold or another protection from outside the app
- The app sending data that it shouldn't send, or keeping a key or position where it shouldn't be
- Problems in a package that the app uses, if they can be used against the app

**A fault that is dangerous in flight or on the bench, but isn't an attack,** goes to the public [bug reports](https://github.com/pajikmuzik/dronesail-gcs/issues/new/choose), so that other pilots see it. Tick "This could hurt someone or crash a vehicle" there.

## Versions

Only the newest version gets fixes. Before the first release, that is the `main` branch.

## Know this about MAVLink

MAVLink messages are not encrypted. The app doesn't sign its messages or check the signatures of others, so anyone who can reach the link can read it and send commands to the vehicle. Protect the link itself: a password on the WiFi, a bind phrase on the radio, and no open UDP or TCP port on a network you don't trust. This is known and doesn't need a report.
