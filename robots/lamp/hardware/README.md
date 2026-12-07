# Hardware

Designs, schematics, and specifications for the Lamp hardware.

<table>
  <tr>
    <td><img src="images/core.jpg" alt="Core: OrangePi 4 Pro, Waveshare bus servo adapter, STS3215 servo"></td>
    <td><img src="images/head.jpg" alt="Head: WS2812 LED ring, USB camera, 4× TTP223 touch sensors around the rim"></td>
  </tr>
</table>

This folder is owned by the hardware team. Upload here:

- Mechanical designs (CAD, STEP, STL, renders)
- PCB schematics and board files (KiCad, Altium, Gerbers)
- BOMs and assembly drawings
- Datasheets for non-standard components
- Wiring diagrams and pinouts
- Enclosure and assembly photos

Large binary CAD files are stored via **Git LFS** (see `.gitattributes`).
File list and revision notes live in [`cad/README.md`](cad/README.md).

PCB:

- [`pcb/`](pcb/README.md) - Pi hat, head power, input button
- [`hat-v2/`](hat-v2/README.md) - HAT v2 main board (`PCB_Lamp_Main_v2`): pin map, changes from v1, PCB faults, test results, reference and sample code
- schematic PDF, Altium, Gerbers per board
- Altium + PDF via Git LFS
