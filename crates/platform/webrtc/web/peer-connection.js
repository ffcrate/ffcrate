export function browserPeers({ streams, deliver, failed, unsupported, hex, unhex }) {
  const peers = new Map();
  const available = () => typeof globalThis.RTCPeerConnection === "function" && streams.available();
  const current = peer => peers.get(peer.id) === peer;
  function publish(peer, kind, ...fields) { if (current(peer)) deliver(peer.callback, "ready", [kind, peer.id, ...fields]); }
  function close(id) {
    const peer = peers.get(id);
    if (!peer) return;
    publish(peer, "state", "closed");
    peers.delete(id);
    for (const channel of peer.channels.values()) channel.close();
    peer.pc.close();
    streams.close(peer.remote.id);
  }
  function addChannel(peer, channel) {
    const label = channel.label;
    if (!label || label.length > 128 || peer.channels.has(label) || peer.channels.size >= 16) { channel.close(); return; }
    peer.channels.set(label, channel);
    channel.binaryType = "arraybuffer";
    const connected = () => publish(peer, "channel", label, "open");
    if (channel.readyState === "open") connected();
    else channel.onopen = connected;
    channel.onclose = () => {
      if (peer.channels.get(label) !== channel) return;
      peer.channels.delete(label);
      publish(peer, "channel", label, "closed");
    };
    channel.onmessage = ({ data }) => {
      const bytes = typeof data === "string" ? new TextEncoder().encode(data) : new Uint8Array(data);
      if (bytes.length > 48 * 1024) { channel.close(); return; }
      publish(peer, "data", label, hex(bytes));
    };
  }
  function configuration(policy, servers) {
    if (!["all", "relay"].includes(policy) || servers.length % 3 || servers.length > 36) throw failed("Invalid ICE configuration");
    const iceServers = [];
    for (let i = 0; i < servers.length; i += 3) {
      const [urls, username, credential] = servers.slice(i, i + 3);
      if (!/^(stuns?|turns?):[^\s@#\\]+$/.test(urls) || urls.length > 512 || username.length > 256 || credential.length > 256) throw failed("Invalid ICE server");
      iceServers.push({ urls, ...(username ? { username, credential } : {}) });
    }
    return { iceServers, iceTransportPolicy: policy };
  }
  function open(id, args, callback) {
    if (peers.has(id) || peers.size >= 16) throw failed("Peer connection limit reached or duplicate identity");
    const [remoteId, ...remaining] = args;
    const [policy, ...servers] = remaining.length % 3 === 0 ? ["all", ...remaining] : remaining;
    const pc = new RTCPeerConnection(configuration(policy, servers));
    try {
      const remote = streams.reserve(remoteId);
      const peer = { id, pc, remote, callback, channels: new Map(), candidates: [] };
      peers.set(id, peer);
      pc.onnegotiationneeded = () => publish(peer, "negotiation");
      pc.onconnectionstatechange = () => publish(peer, "state", pc.connectionState);
      pc.oniceconnectionstatechange = () => publish(peer, "ice_state", pc.iceConnectionState);
      pc.onicegatheringstatechange = () => { if (pc.iceGatheringState === "complete") publish(peer, "ice_complete"); };
      pc.onicecandidate = ({ candidate }) => {
        if (candidate) publish(peer, "ice", candidate.candidate, candidate.sdpMid ?? "", candidate.sdpMLineIndex ?? "");
      };
      pc.ontrack = ({ track }) => {
        if (!current(peer)) return;
        remote.media.addTrack(track);
        track.onended = () => remote.media.removeTrack(track);
        publish(peer, "stream", remote.id);
      };
      pc.ondatachannel = ({ channel }) => addChannel(peer, channel);
      return ["state", id, pc.connectionState];
    } catch (error) { pc.close(); throw error; }
  }
  async function run([verb, id, ...args], callback) {
    if (!available()) throw unsupported("WebRTC");
    if (!/^[1-9]\d{0,19}$/.test(id)) throw failed("Invalid peer identity");
    if (verb === "open") return open(id, args, callback);
    if (verb === "close") { close(id); return []; }
    const peer = peers.get(id);
    if (!peer) throw failed("Peer connection is closed");
    const { pc } = peer;
    const [first, second, third] = args;
    if (verb === "configure") {
      pc.setConfiguration(configuration(first, args.slice(1)));
      return [];
    }
    if (verb === "route") {
      const stats = await pc.getStats();
      const transport = Array.from(stats.values()).find(item => item.type === "transport" && item.selectedCandidatePairId);
      const pair = transport ? stats.get(transport.selectedCandidatePairId) :
        Array.from(stats.values()).find(item => item.type === "candidate-pair" && item.nominated && item.state === "succeeded");
      const local = pair && stats.get(pair.localCandidateId);
      const remote = pair && stats.get(pair.remoteCandidateId);
      if (!local?.candidateType || !remote?.candidateType) throw failed("No active ICE route");
      return ["route", id, local.candidateType, remote.candidateType, local.protocol ?? ""];
    }
    if (verb === "attach") {
      const media = streams.lookup(first).media;
      const senders = pc.getSenders();
      for (const track of media.getTracks()) if (!senders.some(sender => sender.track === track)) pc.addTrack(track, media);
      return [];
    }
    if (verb === "replace") {
      const media = streams.lookup(first).media;
      const tracks = media.getTracks();
      for (const sender of pc.getSenders()) {
        const replacement = tracks.findIndex(track => track.kind === sender.track?.kind);
        if (replacement >= 0) await sender.replaceTrack(tracks.splice(replacement, 1)[0]);
        else if (sender.track) pc.removeTrack(sender);
      }
      for (const track of tracks) pc.addTrack(track, media);
      return [];
    }
    if (verb === "local") {
      const current = pc.localDescription;
      if (!current) throw failed("There is no local session description");
      return ["description", id, current.type, current.sdp];
    }
    if (verb === "offer" || verb === "answer") {
      const description = verb === "offer" ? await pc.createOffer({ iceRestart: first === "1" }) : await pc.createAnswer();
      await pc.setLocalDescription(description);
      const current = pc.localDescription ?? description;
      return ["description", id, current.type, current.sdp];
    }
    if (verb === "remote") {
      if (!["offer", "answer"].includes(first) || !second || second.length > 96 * 1024) throw failed("Invalid session description");
      await pc.setRemoteDescription({ type: first, sdp: second });
      for (const candidate of peer.candidates.splice(0)) await pc.addIceCandidate(candidate);
      return [];
    }
    if (verb === "ice") {
      if (typeof first !== "string" || first.length > 4096 || (second ?? "").length > 256 || (third && !/^\d{1,5}$/.test(third))) throw failed("Invalid ICE candidate");
      const candidate = { candidate: first, sdpMid: second || null, sdpMLineIndex: third ? Number(third) : null };
      if (pc.remoteDescription) await pc.addIceCandidate(candidate);
      else {
        if (peer.candidates.length >= 128) throw failed("The pending ICE queue is full");
        peer.candidates.push(candidate);
      }
      return [];
    }
    if (verb === "channel") {
      if (!first || first.length > 128 || peer.channels.has(first) || peer.channels.size >= 16) throw failed("Invalid, duplicate or excessive data channel");
      addChannel(peer, pc.createDataChannel(first));
      return [];
    }
    if (verb === "send") {
      const channel = peer.channels.get(first);
      if (channel?.readyState !== "open" || typeof second !== "string" || second.length > 96 * 1024) throw failed("Invalid data channel message");
      const message = unhex(second);
      if (channel.bufferedAmount + message.byteLength > 512 * 1024) throw failed("Data channel send queue is full");
      channel.send(message);
      return [];
    }
    throw failed("Unknown WebRTC operation");
  }
  return { available, run, dispose() { for (const id of peers.keys()) close(id); } };
}
