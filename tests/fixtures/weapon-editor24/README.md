# Original weapon editor widgets, 2.4.40.8

`tools/export_weapon_editor_reference.ps1` executes the actual BowWidget,
CrossbowWidget and MusketWidget constructors, packaged XML setters, Measure,
Arrange and Update. A private offscreen WARP device loads unchanged fonts; it
does not represent an original game window or physical input. Inventories and
normalized WidgetInput properties are controlled explicitly. The source database
specifies 26 writable creative slots, matching these courses.

Captured: three complete panel layouts and backgrounds; the 230 × 288 processing
slot draw queue; 36 instructions; 16 draw positions and 117 rounding probes;
14 normal/creative pull traces (56 frames); 25 actual vertical wear bar draws;
and two full owned-inventory courses (34 frames) using the three actual registered
processing behaviors and private InventorySlotWidget.HandleDragDrop.

The courses start with an unstrung crossbow and retain original packed wear.
They execute partial/full pulls, releases, loaded-pull and wrong-item rejection,
then the bow and three musket loading steps. Closing the panel changes no item.
Source instruction updates are allowed to settle after each operation, as the
network/UI acceptance observes settled snapshots rather than original frame time.

Two independent final exports match SHA-256
`a96a102aa77f4d10bb062cfabf64dbf39e2030eb8728422c5c10401b531f609b`.
The manifest hashes decompressed JSON. No aiming, firing, full game scheduler,
original audio output or framebuffer parity is claimed.
