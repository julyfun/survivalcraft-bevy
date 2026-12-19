import init, {cycle_local, local_input, local_save, start_local, local_tick_ms} from "./game.js";
import {locationOf, optional, recoverEdit, sidecar, worldLock, writable} from "./web_storage.js";

const packets = [];
globalThis.sendLocalGamePacket = packet => packets.push(packet[0] >= 0xfd ? packet.slice() : new TextDecoder().decode(packet));

let timer, finish, backingFile, lastFile, pendingSave, writeJob, queueLimit, credit;
let regionDirectory, baselineHandle, baselineText, snapshotBaseline;
let regionsToScan;
const regionFiles = new Map();
const storedRegionNames = new Set();
const stagedRegions = new Map();
const reader = new FileReaderSync();
const regionNames = metadata => Object.values(JSON.parse(metadata).regions ?? {}).map(region => region.file);

globalThis.sliceWorldRegion = (name, offset, size) => {
    const file = stagedRegions.get(name) ?? regionFiles.get(name);
    if (!file || offset + size > file.size) throw new Error(`Invalid terrain extent in ${name}`);
    return file.slice(offset, offset + size);
};
globalThis.readWorldRegion = (name, offset, size) =>
    new Uint8Array(reader.readAsArrayBuffer(globalThis.sliceWorldRegion(name, offset, size)));
globalThis.stageWorldRegion = (name, parts) => stagedRegions.set(name, new Blob(parts));
globalThis.discardStagedWorldRegion = name => stagedRegions.delete(name);
let closing = false;
let background = false;
let saveFailed = false;

function cycle() {
    // Loading can stall the renderer while the authority keeps producing chunks.
    // Use the receiver's queue space before advancing another simulation tick.
    const advanced = !packets.length && credit.packets > 0 && credit.bytes > 0;
    if (advanced) cycle_local();
    let count = 0;
    for (const packet of packets) {
        if (packet.length > queueLimit.bytes) throw new Error("本地世界数据包超过传输上限。");
        if (credit.packets === 0 || packet.length > credit.bytes) break;
        credit.packets--;
        credit.bytes -= packet.length;
        count++;
    }
    if (count) postMessage({packets: packets.splice(0, count)});
    return advanced;
}

async function verifySave() {
    const current = await backingFile.getFile();
    if (current.lastModified !== lastFile.lastModified || current.size !== lastFile.size) {
        throw new Error("存档已由另一个程序修改，本次写入已取消。");
    }
}

async function writeSave(metadata) {
    const names = regionNames(metadata);
    await verifySave();
    for (const name of names) {
        if (regionFiles.has(name)) continue;
        const data = stagedRegions.get(name);
        if (!data) throw new Error(`Missing staged terrain region ${name}`);
        const file = await (await regionDirectory()).getFileHandle(name, {create: true});
        await writable(file, data);
        regionFiles.set(name, await file.getFile());
        storedRegionNames.add(name);
    }
    if (snapshotBaseline && baselineText === undefined) {
        await writable(await baselineHandle(), metadata);
        baselineText = metadata;
    }
    await writable(backingFile, metadata, verifySave);
    lastFile = await backingFile.getFile();
    stagedRegions.clear();
    // Exit waits for the metadata commit. Retire unreferenced regions during gameplay.
    if (closing) return;
    const retained = new Set([...names, ...(baselineText ? regionNames(baselineText) : [])]);
    if (regionsToScan) {
        for await (const entry of regionsToScan.values()) {
            if (closing) return;
            if (entry.kind === "file" && /^r\.-?\d+\.-?\d+\.[0-9a-f]{32}\.dat$/.test(entry.name)) {
                storedRegionNames.add(entry.name);
            }
        }
        regionsToScan = undefined;
    }
    for (const name of storedRegionNames) {
        if (closing) return;
        if (retained.has(name)) continue;
        try {
            await (await regionDirectory()).removeEntry(name);
            regionFiles.delete(name);
            storedRegionNames.delete(name);
        } catch (error) {
            console.warn(`Unable to remove retired terrain region ${name}`, error);
        }
    }
}

async function flush(force = false, final = false) {
    if (writeJob) await writeJob;
    if (closing && !final) return;
    const retry = pendingSave !== undefined;
    writeJob = (async () => {
        if (retry) {
            await writeSave(pendingSave);
            pendingSave = undefined;
        }
        if (!retry || final) {
            pendingSave = local_save(force, final) ?? undefined;
            if (pendingSave !== undefined) {
                await writeSave(pendingSave);
                pendingSave = undefined;
            }
        }
    })();
    try {
        await writeJob;
        if (saveFailed) postMessage({saveError: ""});
        saveFailed = false;
    } finally {
        writeJob = undefined;
    }
}

function backgroundSave(force = false) {
    if (!finish || closing || writeJob) return;
    flush(force).catch(error => {
        if (!saveFailed) postMessage({saveError: String(error)});
        saveFailed = true;
    });
}

async function run(data) {
    const {root, path, settings, elapsed, profile, blocks, database, module} = data;
    background = data.hidden;
    queueLimit = data.queueLimit;
    credit = {...queueLimit};
    await worldLock(path, async () => {
        await init({module_or_path: module});
        if (closing) return;
        let directory, file, save, baseline;
        if (settings) {
            const worlds = await root.getDirectoryHandle("Worlds", {create: true});
            const name = path.split("/")[1];
            if (await optional(() => worlds.getDirectoryHandle(name))) throw new Error("存档目录已存在。");
            directory = await worlds.getDirectoryHandle(name, {create: true});
            file = "world.server.json";
        } else {
            ({directory, file} = await locationOf(root, path));
            await recoverEdit(directory, file);
            backingFile = await directory.getFileHandle(file);
            lastFile = await backingFile.getFile();
            save = await lastFile.text();
            const baselineFile = await optional(() => directory.getFileHandle(sidecar(file, "adventure-restart.json")));
            baseline = baselineFile && await (await baselineFile.getFile()).text();
        }
        const regionFolder = sidecar(file, "regions");
        regionDirectory = () => directory.getDirectoryHandle(regionFolder, {create: true});
        baselineHandle = () => directory.getFileHandle(sidecar(file, "adventure-restart.json"), {create: true});
        baselineText = baseline;
        const storedRegions = await optional(() => directory.getDirectoryHandle(regionFolder));
        const activeRegions = new Set([
            ...(save ? regionNames(save) : []), ...(baseline ? regionNames(baseline) : []),
        ]);
        if (activeRegions.size && !storedRegions) {
            throw new Error("存档的地形文件夹不存在。");
        }
        // A refresh during saving can leave unreferenced files. They are only needed for cleanup.
        regionsToScan = storedRegions;
        await Promise.all([...activeRegions].map(async name => {
            const handle = await storedRegions.getFileHandle(name);
            regionFiles.set(name, await handle.getFile());
            storedRegionNames.add(name);
        }));
        if (closing) return;
        const started = performance.now();
        const makeBaseline = start_local(blocks, database, save, baseline, settings && JSON.stringify(settings), elapsed ?? 0, profile && JSON.stringify(profile));
        snapshotBaseline = makeBaseline;
        const restored = performance.now() - started;
        if (settings) {
            backingFile = await directory.getFileHandle(file, {create: true});
            lastFile = await backingFile.getFile();
            await flush(true, closing);
        } else if (makeBaseline) {
            await writable(await baselineHandle(), save);
            baselineText = save;
        }
        if (closing) return;
        postMessage({restored});
        cycle();
        const tickMs = local_tick_ms();
        let nextTick = performance.now() + tickMs;
        let nextSave = performance.now() + 1000;
        await new Promise((resolve, reject) => {
            finish = resolve;
            function update() {
                try {
                    const now = performance.now();
                    // Catch up a late tick while keeping time for inputs and packet acknowledgements.
                    nextTick = Math.max(nextTick, now - tickMs);
                    while (nextTick <= now && !background && cycle()) {
                        nextTick += tickMs;
                        if (performance.now() - now >= tickMs / 2) break;
                    }
                    if (nextTick <= now) nextTick = now + tickMs;
                    if (now >= nextSave) {
                        nextSave = now + 1000;
                        backgroundSave();
                    }
                    timer = setTimeout(update, Math.max(0, nextTick - performance.now()));
                } catch (error) {
                    reject(error);
                }
            }
            timer = setTimeout(update, tickMs);
        });
    });
}

self.onmessage = async ({data}) => {
    if (data.ping !== undefined) {
        if (!closing && finish) postMessage({pong: data.ping});
    } else if (typeof data.background === "boolean") {
        background = data.background;
    } else if (data.close) {
        if (closing) return;
        closing = true;
        clearTimeout(timer);
        if (!finish) return;
        try {
            local_input('"Goodbye"');
            // A previously failed write doesn't prevent this final attempt.
            await writeJob?.catch(() => {});
            await flush(true, true);
        } catch (error) {
            postMessage({saveError: String(error)});
        } finally {
            finish();
        }
    } else if (data.consumed) {
        credit.bytes += data.consumed.bytes;
        credit.packets += data.consumed.packets;
    } else if (data.flush) {
        backgroundSave(true);
    } else if (data.packet !== undefined) {
        if (!closing) local_input(data.packet);
    } else {
        try {
            await run(data);
        } catch (error) {
            postMessage({error: String(error)});
        } finally {
            clearTimeout(timer);
            postMessage({closed: true});
        }
    }
};

postMessage({ready: true});
