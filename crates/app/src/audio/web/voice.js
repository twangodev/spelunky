export function stream(context, url, loop, rate) {
  const media = new Audio();
  media.preload = 'none';
  media.loop = loop;
  media.playbackRate = rate;
  Reflect.set(media, 'preservesPitch', false);
  const voice = new Voice(context, context.createMediaElementSource(media), media);
  media.src = url;
  return voice;
}

export function buffered(context, buffer, offset) {
  const now = context.currentTime;
  const source = context.createBufferSource();
  source.buffer = buffer;
  source.playbackRate.value = 1;
  const voice = new Voice(context, source);
  voice.offset = offset;
  voice.endsAt = now + Math.max(buffer.duration - offset, 0);
  return voice;
}

class Voice {
  constructor(context, source, media) {
    this.source = source;
    this.media = media;
    this.gain = context.createGain();
    this.panner = context.createStereoPanner();
  }

  setGain(value) { this.gain.gain.value = value; }
  setPan(value) { this.panner.pan.value = value; }
  setStreamRate(value) { if (this.media) this.media.playbackRate = value; }
  rejected() { return this.state === 'rejected'; }

  isFinished(now) {
    return this.media
      ? this.rejected() || this.state === 'finished' || this.media.ended
      : this.endsAt <= now;
  }

  start(gain, pan) {
    this.setGain(gain);
    this.setPan(pan);
    this.source.connect(this.panner);
    this.panner.connect(this.gain);
    this.gain.connect(this.source.context.destination);
    if (this.media) this.play();
    else if (this.offset > 0) this.source.start(0, this.offset);
    else this.source.start();
  }

  play() {
    const attempt = Symbol('play');
    this.state = attempt;
    const settle = state => {
      if (this.state === attempt) this.state = state;
    };
    try {
      this.media.play().then(() => settle('playing'), () => settle('rejected'));
    } catch (error) {
      settle('rejected');
      throw error;
    }
  }

  pause() {
    if (!this.media || this.rejected() || this.state === 'finished') return;
    this.state = 'paused';
    try { this.media.pause(); } catch {}
  }

  resume() {
    if (this.state === 'paused') {
      try { this.play(); } catch {}
    }
  }

  stop() {
    if (this.media) {
      this.state = 'finished';
      try { this.media.pause(); } catch {}
      this.media.removeAttribute('src');
      this.media.load();
    } else {
      try { this.source.stop(); } catch {}
    }
    for (const node of [this.source, this.panner, this.gain]) {
      try { node.disconnect(); } catch {}
    }
  }
}
