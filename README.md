# REDGE

![Language](https://img.shields.io/badge/language-Rust-orange.svg)
![Engine](https://img.shields.io/badge/engine-Renode%201.17.0-blue.svg)
![Platform](https://img.shields.io/badge/portable-Windows%20x64-lightgrey.svg)

**Visual Embedded Network Simulation**

Built with Rust. Powered by Renode.

**Redge Studio** is a desktop tool for building embedded networks and watching firmware run on them. The workflow takes a cue from Cooja. Pick a platform, load firmware, place a few nodes and see what they actually send over the radio.

## Architecture

The project stores the machines, peripheral paths, positions and radio settings. Redge starts a local Renode session, loads the project through the Monitor and advances virtual time in short intervals. Radio and UART events collected during those intervals feed the map and the analysis tools.

Potential links on the map come from the project layout. A delivery animation comes from the Renode radio medium. Delivery to an emulated radio and delivery to a firmware application are separate observations. Unicast delivery metrics require correlated packet IDs, and RPL parent information requires a report from the firmware.

## Features

- **Topology editing**. Place and clone nodes, change radio positions and configure range, loss and seed.
- **Node import**. Add a batch from a `.repl` platform and an optional `.elf`. You can also bring nodes from another `.redge` project.
- **Simulation controls**. Start, pause, step by a virtual duration or choose a target speed from 0.25× to 4×. Throughput depends on the host and the firmware.
- **Live tools**. Inspect radio events, timelines, UART, metrics and frame captures. Export events as JSON Lines or radio frames as PCAP.
- **Command-line tools**. Validate projects, export Renode scripts, run a project for a fixed duration or generate a seed sweep.

## Getting Started

### Windows portable

Make sure you have installed Renode and his path defined on the enviroment variables. Redge supports the [official Renode 1.17.0 portable runtime](https://github.com/renode/renode/releases/tag/v1.17.0).

Extract the ZIP and keep `runtime` beside `Redge Studio.exe`. Open the executable and select **Start simulation**.

Want to try your own firmware? Open **Nodes**, choose a platform and an ELF, then select the number of copies. Set the radio and UART peripheral paths if the platform uses names other than the CC2538 defaults. The **Environment** tab holds the radio settings and the controls for attaching to an external Renode.

### Build from source

You'll need Rust 1.88 or later. Run these commands from the repository root.

```sh
cargo build --locked --workspace
cargo test --locked --workspace
cargo run --locked -p redge-app
```

For a source build, Redge can use Renode from your PATH or the path entered in **Environment**. You can also set `REDGE_RENODE` to the executable path.

```sh
cargo run --locked -p redge-cli -- validate examples/live-mesh.redge
cargo run --locked -p redge-cli -- export examples/live-mesh.redge mesh.resc
cargo run --locked -p redge-cli -- run examples/live-mesh.redge 2 1240
```

Relative firmware and local platform paths are resolved beside the project file.
If a relative platform is absent there, Renode resolves it using its own resource
paths. When saving, assets inside the destination project folder are written
relative to that folder.

Use the recorder for long runs or comparisons across seeds. Point
`REDGE_RENODE` at the Renode executable when it is outside PATH.

```sh
cargo run --locked -p redge-cli -- record examples/unicast.redge 1.25 unicast-run
cargo run --locked -p redge-cli -- sweep-run examples/unicast.redge 1.25 runs 42 43
```

Each new run directory contains `events.jsonl`, `radio.pcap`, coverage sidecars,
and `metrics.json` on completion. The recorder writes events and frames
incrementally, then reads the event file to calculate the final summary.
Coverage records the virtual interval, retained record timestamps, Renode
buffer overflow, invalid records, and history removed in the GUI. The GUI
provides a rolling history and saves coverage sidecars with live exports.

The two-node unicast example reports each send attempt and validated frame
read by the receiving firmware over UART. The collector timestamps these
reports in virtual time. Its latency includes receiver polling and reporting.
Move the receiver outside the configured range to compare delivery rates.
The Windows live check runs both examples from a different working directory.

```sh
cargo build --locked -p redge-cli
python tools/test_live.py target/debug/redge-cli.exe
```

To build the Windows portable bundle, download `renode-1.17.0.windows-portable.zip` from the release above and run this from the workspace:

```sh
python tools/package_portable.py renode-1.17.0.windows-portable.zip target/debug/redge-app.exe Redge-Studio-Portable.zip
```

The repository contains the demo ELF and icon resources so a regular Cargo build
doesn't need a firmware toolchain or a Windows resource compiler. To update them,
rebuild the CC2538 firmware with Clang and LLD and regenerate the icon with Python.
Run the resource compiler from the `assets` directory.

```sh
clang --target=arm-none-eabi -mcpu=cortex-m3 -mthumb -Os -ffreestanding -nostdlib -fuse-ld=lld -T examples/firmware/beacon.ld examples/firmware/beacon.c -o examples/firmware/beacon.elf
clang --target=arm-none-eabi -mcpu=cortex-m3 -mthumb -Os -ffreestanding -nostdlib -fuse-ld=lld -T examples/firmware/beacon.ld -DTRANSMITTER examples/firmware/unicast.c -o examples/firmware/unicast-tx.elf
clang --target=arm-none-eabi -mcpu=cortex-m3 -mthumb -Os -ffreestanding -nostdlib -fuse-ld=lld -T examples/firmware/beacon.ld examples/firmware/unicast.c -o examples/firmware/unicast-rx.elf
python tools/make_icons.py
cd assets
llvm-rc /fo redge.res redge.rc
```

## A radio playground

The Live CC2538 mesh in `examples/live-mesh.redge` uses a tiny bare-metal program in `examples/firmware/beacon.c`. The firmware transmits a broadcast every half virtual second. Try moving a node out of range and watch which deliveries disappear. For a quick check of the map without loading firmware, **Preview** generates a synthetic trace.

## Project Structure

```text
crates/
  redge-app/      Desktop UI and live telemetry
  redge-core/     Project model, event data, metrics and PCAP
  redge-renode/   Monitor transport and process management
  redge-cli/      Project validation, script export, runs and seed sweeps
examples/
  firmware/       CC2538 demo source, linker script and ELF
  live-mesh.redge Six-node broadcast demo
assets/           Brand artwork and Windows icon resources
tools/            Packaging, icon generation and fixture checks
```

## License

The Redge source is available under the [MIT License](LICENSE). The runtime distributed with the Windows bundle includes Renode and its third-party notices under `runtime/renode/licenses`.
