// Session-only acoustic similarity heuristic, never an authentication factor.
#[derive(Default)]
pub struct SpeakerFilter {
    pub enabled: bool,
    pub count: usize,
    profiles: Vec<Features>,
    vectors: Vec<Vec<f32>>,
}

struct Features {
    pitch: f32,
    spectrum: [f32; 12],
}

impl Features {
    fn extract(samples: &[f32]) -> Option<Self> {
        let mut pitches = Vec::new();
        let mut spectrum = [0.0; 12];
        for frame in samples.chunks_exact(640) {
            // Downsample to 8 kHz for normalized autocorrelation.
            let mut x = [0.0; 320];
            for (v, pair) in x.iter_mut().zip(frame.chunks_exact(2)) {
                *v = (pair[0] + pair[1]) * 0.5;
            }
            let energy = x.iter().map(|v| v*v).sum::<f32>();
            if energy < 320.0 * 0.003f32.powi(2) { continue; }
            let mut best = 0.48;
            let mut period = 0;
            for lag in 20..=114 {
                let dot = x[lag..].iter().zip(&x).map(|(a,b)| a*b).sum::<f32>();
                let score = dot / energy;
                if score > best { best = score; period = lag; }
            }
            if period == 0 { continue; }
            pitches.push(8000.0 / period as f32);
            for (k, value) in spectrum.iter_mut().enumerate() {
                let lag = k + 1;
                *value += x[lag..].iter().zip(&x).map(|(a,b)| a*b).sum::<f32>() / energy;
            }
        }
        if pitches.len() < 3 { return None; }
        pitches.sort_by(f32::total_cmp);
        for v in &mut spectrum { *v /= pitches.len() as f32; }
        Some(Self { pitch: pitches[pitches.len()/2], spectrum })
    }

    fn similar(&self, other: &Self) -> bool {
        let distance = self.spectrum.iter().zip(other.spectrum)
            .map(|(a,b)| (a-b).powi(2)).sum::<f32>() / 12.0;
        (self.pitch / other.pitch).log2().abs() < 0.42 && distance < 0.035
    }
}

impl SpeakerFilter {
    pub fn accept_embedding(&mut self, mut v: Vec<f32>) -> Result<(), String> {
        if !self.enabled { return Ok(()); }
        let norm = v.iter().map(|a| a*a).sum::<f32>().sqrt();
        if v.len() != 512 || !norm.is_finite() || norm < 1e-6 {
            return Err("No usable speaker embedding. Repeat a longer phrase.".into());
        }
        for a in &mut v { *a /= norm; }
        let matches = self.vectors.iter().filter(|other|
            other.iter().zip(&v).map(|(a,b)| a*b).sum::<f32>() >= 0.52
        ).count();
        if matches < self.vectors.len().min(2) { return Err("Voice mismatch. Command ignored.".into()); }
        if self.vectors.len() < 3 {
            self.vectors.push(v);
            self.count = self.vectors.len();
            return Err(if self.count == 3 {
                "Neural voice learned (3/3) for this session. Ready for commands.".into()
            } else {
                format!("Neural voice enrollment {}/3. Sample kept locally.", self.count)
            });
        }
        Ok(())
    }

    pub fn check(&mut self, samples: &[f32]) -> Result<(), String> {
        if !self.enabled { return Ok(()); }
        let Some(features) = Features::extract(samples) else {
            return Err("No clear voice detected. Please repeat.".into());
        };
        if self.count < 3 {
            if samples.len() < 24000 {
                return Err("Speak a longer phrase, then pause.".into());
            }
            if !self.profiles.is_empty() && !self.profiles.iter().any(|f| f.similar(&features)) {
                return Err("Voice differed from the first sample. Repeat or reset.".into());
            }
            self.profiles.push(features);
            self.count = self.profiles.len();
            return Err(if self.count == 3 { "Voice learned for this session. Ready for commands.".into() }
                else { format!("Voice sample {}/3 saved. Speak another phrase.", self.count) });
        }
        if self.profiles.iter().filter(|f| f.similar(&features)).count() >= 2 { Ok(()) }
        else { Err("Command ignored. Voice did not match.".into()) }
    }
}

#[test]
fn enrollment_never_executes_and_rejects_different_pitch() {
    let tone = |hz: f32| (0..32000).map(|i| 0.1*(i as f32*hz*std::f32::consts::TAU/16000.).sin()).collect::<Vec<_>>();
    let mut gate = SpeakerFilter { enabled:true, ..Default::default() };
    assert!(gate.check(&[0.; 32000]).is_err());
    for _ in 0..3 { assert!(gate.check(&tone(150.)).is_err()); }
    assert!(gate.check(&tone(150.)).is_ok());
    assert!(gate.check(&tone(260.)).is_err());
}
