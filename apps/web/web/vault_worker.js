// Runs packages/vault away from the page's own thread: unlocking takes about a second.
// `scripts/build-vault.sh` puts vault.wasm next to this file.

let memory;

const vault = (async () => {
  const response = await fetch("vault.wasm");
  if (!response.ok) throw new Error(`vault.wasm: ${response.status}`);
  const module = await WebAssembly.compile(await response.arrayBuffer());
  const imports = {
    app: {
      random: (address, length) => {
        // The browser hands out at most 65,536 random bytes at a time.
        for (let done = 0; done < length; done += 65536) {
          const size = Math.min(65536, length - done);
          crypto.getRandomValues(new Uint8Array(memory.buffer, address + done, size));
        }
      },
    },
  };
  // A dependency brings wasm-bindgen's imports along. Nothing here calls them.
  for (const { module: from, name } of WebAssembly.Module.imports(module)) {
    imports[from] ??= {};
    imports[from][name] ??= () => {
      throw new Error(`vault.wasm called ${name}`);
    };
  }
  const instance = await WebAssembly.instantiate(module, imports);
  memory = instance.exports.memory;
  return instance.exports;
})();

self.onmessage = async ({ data: request }) => {
  const { fairshare_alloc, fairshare_call, fairshare_free } = await vault;
  const address = fairshare_alloc(request.length);
  new Uint8Array(memory.buffer, address, request.length).set(request);
  const reply = fairshare_call(address, request.length);
  fairshare_free(address, request.length);
  const length = 4 + new DataView(memory.buffer, reply, 4).getUint32(0, true);
  const answer = new Uint8Array(memory.buffer, reply + 4, length - 4).slice();
  fairshare_free(reply, length);
  self.postMessage(answer, [answer.buffer]);
};

vault.catch((error) => {
  // Tells the page, which waits for an answer.
  setTimeout(() => {
    throw error;
  });
});
