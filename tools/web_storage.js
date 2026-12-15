const ACCESS = {mode: "readwrite"};
const WORLD_FILE = "world.server.json";

export async function optional(open) {
    try {
        return await open();
    } catch (error) {
        if (error.name !== "NotFoundError") throw error;
    }
}

export function sidecar(file, extension) {
    return file.slice(0, -"json".length) + extension;
}

export async function writable(file, data, verify) {
    const stream = await file.createWritable({mode: "exclusive"});
    try {
        await stream.write(data);
        await verify?.();
        await stream.close();
    } catch (error) {
        await stream.abort().catch(() => {});
        throw error;
    }
}

export function worldLock(path, action) {
    return navigator.locks.request(`survivalcraft-world:${path.toLowerCase()}`, {ifAvailable: true}, lock => {
        if (!lock) throw new Error("这个世界已在另一个网页中打开。");
        return action();
    });
}

export async function locationOf(root, path) {
    const [first, sub, file] = path.split("/");
    if (first === "Worlds" && sub && file === WORLD_FILE && path === `Worlds/${sub}/${file}`) {
        const worlds = await root.getDirectoryHandle(first);
        return {directory: await worlds.getDirectoryHandle(sub), file, parent: worlds, entry: sub};
    }
    if (path === first && first.endsWith(".server.json")) {
        return {directory: root, file: first, parent: root, entry: first};
    }
    throw new Error("存档路径无效。");
}

export async function recoverEdit(directory, file) {
    const journalName = sidecar(file, "world-edit.json");
    const journal = await optional(() => directory.getFileHandle(journalName));
    if (!journal) return;
    const {version, before, after, snapshot} = JSON.parse(await (await journal.getFile()).text());
    if (version !== 1 || typeof before !== "string" || typeof after !== "string"
        || !["Keep", "ReplaceAfter", "Delete"].includes(snapshot)) {
        throw new Error("存档属性事务无效。");
    }
    const save = await directory.getFileHandle(file);
    const current = await (await save.getFile()).text();
    if (current !== before && current !== after) throw new Error("存档在属性事务以外被修改。");
    if (snapshot !== "Keep" && await optional(() => directory.getDirectoryHandle(sidecar(file, "adventure-restart-source")))) {
        throw new Error("此存档依赖原版地形文件，请用桌面版打开。");
    }
    const baseline = sidecar(file, "adventure-restart.json");
    if (snapshot === "ReplaceAfter") {
        await writable(await directory.getFileHandle(baseline, {create: true}), after);
    }
    if (current !== after) await writable(save, after);
    if (snapshot === "Delete") await optional(() => directory.removeEntry(baseline));
    await directory.removeEntry(journalName);
    return after;
}

async function rememberedDirectory(handle) {
    const opening = indexedDB.open("survivalcraft-worlds", 1);
    opening.onupgradeneeded = () => opening.result.createObjectStore("settings");
    const database = await new Promise((resolve, reject) => {
        opening.onsuccess = () => resolve(opening.result);
        opening.onerror = () => reject(opening.error);
    });
    try {
        return await new Promise((resolve, reject) => {
            const transaction = database.transaction("settings", handle ? "readwrite" : "readonly");
            const store = transaction.objectStore("settings");
            const request = handle ? store.put(handle, "directory") : store.get("directory");
            transaction.oncomplete = () => resolve(request.result);
            transaction.onabort = () => reject(transaction.error);
        });
    } finally {
        database.close();
    }
}

async function* saves(root) {
    for await (const child of root.values()) {
        if (child.kind === "file" && child.name.endsWith(".server.json")) yield [child.name, child];
        if (child.kind === "directory" && child.name === "Worlds") {
            for await (const world of child.values()) {
                if (world.kind !== "directory") continue;
                const save = await optional(() => world.getFileHandle(WORLD_FILE));
                if (save) yield [`Worlds/${world.name}/${WORLD_FILE}`, save];
            }
        }
    }
}

export async function installWorldStorage(game, openLocalGame, waitForSave) {
    const browserStorage = typeof window.showDirectoryPicker !== "function";
    let root = browserStorage ? undefined : await rememberedDirectory().catch(() => undefined);
    let ready = false;
    const storageReady = async () => !!root && (browserStorage ||
        (await root.queryPermission(ACCESS).catch(() => "denied")) === "granted");
    let response;
    window.takeWorldStorageResult = () => {
        const result = response;
        response = undefined;
        return result;
    };

    async function list(warning = "") {
        const entries = [];
        if (ready) {
            await waitForSave();
            for await (const [path, handle] of saves(root)) {
                const file = await optional(() => handle.getFile());
                if (!file) continue;
                entries.push(JSON.parse(game.describe_web_world(path, file.lastModified, file.size, await file.text())));
            }
        }
        return {kind: "entries", entries, warning};
    }

    async function chooseDirectory(choose) {
        if (browserStorage) {
            root ??= await navigator.storage.getDirectory();
            ready = true;
            return list();
        }
        if (root && !choose) {
            ready = (await root.requestPermission(ACCESS)) === "granted";
            return list();
        }
        // Let the shared menu paint its directory instructions before the native dialog opens.
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        try {
            root = await window.showDirectoryPicker({...ACCESS, startIn: "documents"});
        } catch (error) {
            if (error.name === "AbortError") return list();
            throw error;
        }
        ready = true;
        let warning;
        try {
            await rememberedDirectory(root);
        } catch {
            warning = "无法记住存档目录，下次打开网页时需重新选择。";
        }
        return list(warning);
    }

    async function run({kind, choose, path, settings, elapsed, profile, draft, edit}) {
        if (kind === "directory") return chooseDirectory(choose);
        await waitForSave();
        ready = await storageReady();
        if (kind === "refresh") return list();
        if (!ready) throw new Error("请重新授权存档目录。");
        if (kind === "create") path = `Worlds/World-${crypto.randomUUID()}/${WORLD_FILE}`;
        if (kind === "load" || kind === "create") {
            return {kind: "world", transport: openLocalGame(root, path, settings, elapsed, profile)};
        }
        return worldLock(path, async () => {
            const {directory, file, parent, entry} = await locationOf(root, path);
            if (kind === "delete") {
                await parent.removeEntry(entry, {recursive: directory !== root});
                if (directory === root) {
                    await optional(() => root.removeEntry(sidecar(file, "adventure-restart.json")));
                    await optional(() => root.removeEntry(sidecar(file, "world-edit.json")));
                    await optional(() => root.removeEntry(sidecar(file, "regions"), {recursive: true}));
                }
                return {kind: "closed"};
            }
            await recoverEdit(directory, file);
            const before = await (await (await directory.getFileHandle(file)).getFile()).text();
            const properties = (kind, data) => ({kind, draft: JSON.parse(game.web_world_properties(path, data))});
            if (kind === "properties" || kind === "editPlayer") return properties(kind, before);
            const transaction = game.prepare_web_world_edit(JSON.stringify(draft), JSON.stringify(edit), before);
            if (transaction !== "null") {
                const journal = await directory.getFileHandle(sidecar(file, "world-edit.json"), {create: true});
                await writable(journal, transaction);
                const after = await recoverEdit(directory, file);
                if (edit.Player) return properties("playerSaved", after);
            }
            return {kind: "closed"};
        });
    }

    window.requestWorldStorage = (request) => {
        run(JSON.parse(request)).catch(async error => {
            if (error.name === "NotAllowedError") {
                ready = await storageReady();
            }
            return {kind: "error", message: error.message ?? String(error)};
        }).then(result => { response = JSON.stringify({ready, result}); });
    };
}
