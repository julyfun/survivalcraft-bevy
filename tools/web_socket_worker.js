const maxFrame = 2 * 1024 * 1024;

async function decodeCompressed(packet, size) {
    const encoded = new Blob([new Uint8Array(packet, 4)]);
    const reader = encoded.stream().pipeThrough(new DecompressionStream("deflate")).getReader();
    const decoder = new TextDecoder("utf-8", {fatal: true});
    let text = "";
    let remaining = size;
    try {
        while (true) {
            const {value, done} = await reader.read();
            if (done) break;
            remaining -= value.byteLength;
            if (remaining < 0) throw new Error("Incorrect game frame size");
            text += decoder.decode(value, {stream: true});
        }
        if (remaining !== 0) throw new Error("Incorrect game frame size");
        return text + decoder.decode();
    } finally {
        await reader.cancel();
    }
}

// Keep socket I/O, decompression and echo timing off the renderer's event loop.
self.onmessage = ({data: {url, queueLimit, sendLimit}}) => {
    const endpoint = new URL(url);
    if (typeof DecompressionStream === "function") endpoint.searchParams.set("frames", "deflate");
    const socket = new WebSocket(endpoint);
    socket.binaryType = "arraybuffer";
    const credit = {...queueLimit};
    let delivery = Promise.resolve();
    let failed = false;
    let probe;

    function fail() {
        failed = true;
        socket.close();
    }

    socket.onopen = () => postMessage({open: true});
    socket.onclose = async () => {
        await delivery;
        postMessage({closed: true});
        self.close();
    };
    socket.onmessage = ({data: packet}) => {
        if (failed || socket.readyState >= WebSocket.CLOSING) return;
        const text = typeof packet === "string";
        if (text && packet.startsWith('{"Pong":')) {
            try {
                const nonce = JSON.parse(packet).Pong?.nonce;
                if (Number.isInteger(nonce) && nonce > 0 && nonce <= 0xffffffff) {
                    if (probe?.nonce === nonce) {
                        postMessage({pong: nonce, elapsed: performance.now() - probe.sent});
                        probe = undefined;
                    }
                    return;
                }
            } catch {
                // Let the game decoder report malformed messages.
            }
        }
        const size = text ? packet.length : packet.byteLength > 4 && packet.byteLength <= maxFrame
            ? new DataView(packet).getUint32(0, true) : 0;
        if (size === 0 || size > maxFrame || credit.packets === 0 || size > credit.bytes) {
            socket.close();
            return;
        }
        credit.packets--;
        credit.bytes -= size;
        delivery = delivery.then(async () => {
            if (failed) return;
            const decoded = text ? packet : await decodeCompressed(packet, size);
            credit.bytes += size - decoded.length;
            postMessage({packet: decoded});
        }).catch(fail);
    };

    self.onmessage = ({data}) => {
        if (data.close) {
            socket.close();
        } else if (data.consumed) {
            credit.bytes += data.consumed.bytes;
            credit.packets += data.consumed.packets;
        } else if (socket.readyState === WebSocket.OPEN) {
            if (socket.bufferedAmount > sendLimit) {
                socket.close();
            } else if (data.ping !== undefined) {
                probe = {nonce: data.ping, sent: performance.now()};
                socket.send(JSON.stringify({Ping: {nonce: data.ping}}));
            } else {
                socket.send(data.packet);
                postMessage({sent: data.packet.length});
            }
        }
    };
};
