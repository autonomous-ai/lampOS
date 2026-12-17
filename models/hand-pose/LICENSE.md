# Licence of the hand pose net's weights

The hand pose net's weights (`os/crates/eyes/src/hands/pose_net/weights.rs`,
and the numbers in `os/crates/eyes/tests/fixtures/hands/pose_net.json`) are
licensed under the Creative Commons Attribution-ShareAlike 4.0 International
licence (CC BY-SA 4.0): https://creativecommons.org/licenses/by-sa/4.0/legalcode.
The rest of this repository keeps its own licence.

They are adapted material of HaGRID (HAnd Gesture Recognition Image Dataset)
by Alexander Kapitanov, Karina Kvanchiani, Alexander Nagaev, Roman Kraynov and
Andrei Makhliarchuk, https://github.com/hukenovs/hagrid, licensed under the
licensor's "Public license with attribution and conditions reserved" (a
reworking of CC BY-SA 4.0; its text is in `HAGRID-LICENSE.txt` and at
https://github.com/hukenovs/hagrid/blob/master/license/en_us.pdf). Changes:
the hand landmarks were read from HaGRID's pictures by the lamp's hand path,
and a net was trained on those numbers; no picture is included.

They also learnt from hand landmarks read from the AMI Meeting Corpus
(CC BY 4.0). They did not learn from HMDB51, whose licence is unclear: it is
used only to measure them.

The licensor gives no warranty: see section 5 of `HAGRID-LICENSE.txt` and of
the CC BY-SA 4.0 legal code. `SOURCE.md` says how the weights were made.
