# Original electricity queries and courses

`reference.json.gz` contains direct, unmodified execution of Survivalcraft
2.4.40.8 through `tools/export_electricity_reference.ps1`.
The executable and Engine hashes are embedded in `assemblies`.
The raw SHA-256 is recorded in `manifest.json` and reproduced by two independent
exports (`target/electricity-reference-complete` and `target/electricity-reference-repeat`).

The fixture covers 110,592 connector queries, 120 connection paths, wire-face
connectivity, orientation tables, paint isolation masks, voltage packing,
720 scheduler frames, 144 button frames and 270 full network frames.
The three networks exercise switching, wire removal/reconnection, mismatched
wire colors and delayed chunk behavior notifications. The original subsystem
builds its own elements and connections and executes its own update queue.
Controlled inputs are terrain, readiness, time steps and ordinary notifications.
Lamp ChangeCell notifications are delivered on the following update frame.

`src/data/electricity24.bin.gz` stores immutable lookup tables only. Source
traces and expected voltages are not production inputs. Rust independently
executes the scheduler, wire-domain search, signal propagation and lamp/button
rules, comparing values, float bits, topology, evaluation counts and queues.

Production supports wire, battery, bulb, switch and button. Captured ports for
LED and gates are reference data for later work, not a completion claim.
Transport, persistence and native rendering have separate acceptance evidence.
