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

## The decision on shipping them (recorded for the PM's B1 on #10818, 16 Dec)

- **The question** (#10818 c7760789979, 16 Dec, to the PM): may the HaGRID-trained weights ship under CC BY-SA 4.0
  with HaGRID's attribution, apart from the code's licence?
- **What is on the record:**
  - The product owner, 16 Dec, relayed on #8964 c7764667433: "you should just ignore the license and terms for now,
    just use whatever you need to reach the goals"; each set's licence is recorded, as here, so a clean-up before a
    customer release knows what to replace.
  - The PM's rule for customers' lamps (#8964 c7758865118, item 1), kept by Backend (#8964 c7768224324): a model
    trained on data whose terms rule out commercial use is not published to customers' lamps.
  - HaGRID's licence allows commercial use, with attribution, and ShareAlike on adapted material
    (`HAGRID-LICENSE.txt`, section 3(b)). The Hugging Face mirror the stills came from
    (`cj-mills/hagrid-sample-30k-384p`) is tagged `cc-by-sa-4.0`.
- **So** the weights are on the side of that rule that ships, offered under CC BY-SA 4.0 with the attribution above.
  HMDB51, whose licence is unclear, has been out of them since 17 Dec.
- **Not yet on the record:** a line of the PM's answering c7760789979 itself.
