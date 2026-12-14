    let audioCtx = null;

    function ensureAudioCtx() {
      if (!audioCtx) {
        const AudioContextClass = window.AudioContext || window.webkitAudioContext;
        if (AudioContextClass) {
          audioCtx = new AudioContextClass();
        }
      }
      if (audioCtx && audioCtx.state === 'suspended') {
        audioCtx.resume();
      }
    }

    /**
     * Synthesizes a single crisp wooden clapper knock
     */
    function triggerSingleWoodKnock(startTime) {
      if (!audioCtx) return;

      // 1. Pitched resonant woodblock body
      const osc = audioCtx.createOscillator();
      const oscGain = audioCtx.createGain();
      osc.type = 'triangle';
      osc.frequency.setValueAtTime(860, startTime);
      osc.frequency.exponentialRampToValueAtTime(340, startTime + 0.065);

      oscGain.gain.setValueAtTime(0.001, startTime);
      oscGain.gain.linearRampToValueAtTime(0.75, startTime + 0.004);
      oscGain.gain.exponentialRampToValueAtTime(0.001, startTime + 0.075);

      osc.connect(oscGain);
      oscGain.connect(audioCtx.destination);
      osc.start(startTime);
      osc.stop(startTime + 0.08);

      // 2. Bandpass-filtered noise burst for authentic wooden impact transient
      const bufferSize = Math.floor(audioCtx.sampleRate * 0.05);
      const noiseBuffer = audioCtx.createBuffer(1, bufferSize, audioCtx.sampleRate);
      const output = noiseBuffer.getChannelData(0);
      for (let i = 0; i < bufferSize; i++) {
        output[i] = Math.random() * 2 - 1;
      }

      const whiteNoise = audioCtx.createBufferSource();
      whiteNoise.buffer = noiseBuffer;

      const bandpass = audioCtx.createBiquadFilter();
      bandpass.type = 'bandpass';
      bandpass.frequency.setValueAtTime(1150, startTime);
      bandpass.Q.setValueAtTime(4.5, startTime);

      const noiseGain = audioCtx.createGain();
      noiseGain.gain.setValueAtTime(0.85, startTime);
      noiseGain.gain.exponentialRampToValueAtTime(0.001, startTime + 0.045);

      whiteNoise.connect(bandpass);
      bandpass.connect(noiseGain);
      noiseGain.connect(audioCtx.destination);
      whiteNoise.start(startTime);
    }

    /**
     * Plays exact GAMMA audio cues:
     * - 'knock10': Triple wooden knock (at 0:10 left in round)
     * - 'horn0': Loud sustained arena air-horn (at 0:00 end of round)
     * - 'whistle10': Pea-trill referee whistle (at 0:10 left in 1-min rest)
     * - 'start': Short start tone
     */
    function playSoundEvent(type) {
      if (state.muted) return;
      try {
        ensureAudioCtx();
        if (!audioCtx) return;
        const now = audioCtx.currentTime;

        if (type === 'knock10') {
          // Triple wooden knock spaced 190ms apart
          triggerSingleWoodKnock(now);
          triggerSingleWoodKnock(now + 0.19);
          triggerSingleWoodKnock(now + 0.38);
          return;
        }

        if (type === 'horn0') {
          // Sustained loud dual-tone air horn / buzzer (1.25 seconds)
          const duration = 1.25;
          const freqs = [392.0, 493.88, 587.33];
          freqs.forEach((freq) => {
            const osc = audioCtx.createOscillator();
            const filter = audioCtx.createBiquadFilter();
            const gain = audioCtx.createGain();

            osc.type = 'sawtooth';
            osc.frequency.setValueAtTime(freq, now);
            osc.frequency.linearRampToValueAtTime(freq * 0.985, now + duration);

            filter.type = 'lowpass';
            filter.frequency.setValueAtTime(1800, now);

            gain.gain.setValueAtTime(0.001, now);
            gain.gain.linearRampToValueAtTime(0.24, now + 0.03);
            gain.gain.setValueAtTime(0.22, now + duration - 0.12);
            gain.gain.exponentialRampToValueAtTime(0.0008, now + duration);

            osc.connect(filter);
            filter.connect(gain);
            gain.connect(audioCtx.destination);
            osc.start(now);
            osc.stop(now + duration);
          });
          return;
        }

        if (type === 'whistle10') {
          // Sharp Referee Whistle with 34Hz pea-trill modulation (0.85 seconds)
          const duration = 0.85;
          const carrier = audioCtx.createOscillator();
          const trillOsc = audioCtx.createOscillator();
          const trillGain = audioCtx.createGain();
          const mainGain = audioCtx.createGain();

          carrier.type = 'sine';
          carrier.frequency.setValueAtTime(2820, now);
          carrier.frequency.linearRampToValueAtTime(2940, now + 0.15);
          carrier.frequency.setValueAtTime(2880, now + duration - 0.1);

          // Pea trill modulation
          trillOsc.type = 'sine';
          trillOsc.frequency.setValueAtTime(34, now);
          trillGain.gain.setValueAtTime(140, now);

          trillOsc.connect(trillGain);
          trillGain.connect(carrier.frequency);

          mainGain.gain.setValueAtTime(0.001, now);
          mainGain.gain.linearRampToValueAtTime(0.32, now + 0.03);
          mainGain.gain.setValueAtTime(0.30, now + duration - 0.08);
          mainGain.gain.exponentialRampToValueAtTime(0.0008, now + duration);

          carrier.connect(mainGain);
          mainGain.connect(audioCtx.destination);

          carrier.start(now);
          trillOsc.start(now);
          carrier.stop(now + duration);
          trillOsc.stop(now + duration);
          return;
        }

        if (type === 'start') {
          const osc = audioCtx.createOscillator();
          const gain = audioCtx.createGain();
          osc.type = 'triangle';
          osc.frequency.setValueAtTime(523.25, now);
          gain.gain.setValueAtTime(0.2, now);
          gain.gain.exponentialRampToValueAtTime(0.001, now + 0.35);
          osc.connect(gain);
          gain.connect(audioCtx.destination);
          osc.start(now);
          osc.stop(now + 0.36);
        }
      } catch (err) {
        console.warn('Audio error:', err);
      }
    }

    // =========================================================================
