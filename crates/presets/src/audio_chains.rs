//! Audio chains: Premiere-style Audio Effects stacks built from registered audio effect ids and their
//! registered parameter ids. Each chain ships at five intensity levels (values scaled, then clamped to the
//! parameter's registered range). Generated from the table below; every parameter range was read from
//! `crates/project/src/effect/audio.rs` when the table was written.

use crate::after_effects_vault::{Anchor, Category, Lane, Preset, Value, FPS};

/// Intensity levels: name and multiplier applied to each chain value.
pub const LEVELS: [(&str, f32); 5] = [
    ("Sutil", 0.5),
    ("Leve", 0.75),
    ("Médio", 1.0),
    ("Forte", 1.25),
    ("Extremo", 1.5),
];

/// One audio parameter of a chain: its effect, parameter id, value and registered range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Param {
    pub effect: &'static str,
    pub param: &'static str,
    pub value: f32,
    pub min: f32,
    pub max: f32,
}

/// A named chain with search tags.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chain {
    pub name: &'static str,
    pub tags: &'static str,
    pub params: &'static [Param],
}

const fn p(effect: &'static str, param: &'static str, value: f32, min: f32, max: f32) -> Param {
    Param { effect, param, value, min, max }
}

/// Frames per preset (two seconds at the vault's frame rate).
pub const FRAMES: u16 = 48;

/// The chain table.
pub const CHAINS: &[Chain] = &[
    Chain {
        name: "Voz Cristalina",
        tags: "voz,vocal,clareza,podcast,narração",
        params: &[
            p("speech_enhance", "mix", 100.0, 0.0, 100.0),
            p("deesser", "frequency", 6000.0, 2000.0, 12000.0),
            p("deesser", "reduction", 6.0, 0.0, 24.0),
            p("denoise", "amount", 40.0, 0.0, 100.0),
        ],
    },
    Chain {
        name: "Narração Esportiva",
        tags: "narração,esporte,locução,estádio,comentário",
        params: &[
            p("single_band_compressor", "ratio", 4.0, 1.0, 30.0),
            p("single_band_compressor", "attack", 10.0, 0.1, 300.0),
            p("single_band_compressor", "release", 100.0, 1.0, 3000.0),
            p("speech_enhance", "mix", 100.0, 0.0, 100.0),
            p("treble", "boost", 3.0, -24.0, 24.0),
        ],
    },
    Chain {
        name: "Sub-Bass Boost",
        tags: "sub-bass,graves,impacto,bass,cinema",
        params: &[
            p("bass", "boost", 8.0, -24.0, 24.0),
            p("hard_limiter", "boost", 4.0, -30.0, 30.0),
        ],
    },
    Chain {
        name: "Eco de Estádio",
        tags: "eco,estádio,reverb,arena,esporte",
        params: &[
            p("analog_delay", "delay", 260.0, 5.0, 8000.0),
            p("analog_delay", "wet", 40.0, 0.0, 100.0),
            p("analog_delay", "feedback", 25.0, 0.0, 200.0),
            p("studio_reverb", "room", 80.0, 0.0, 100.0),
            p("studio_reverb", "decay", 70.0, 0.0, 100.0),
            p("studio_reverb", "wet", 35.0, 0.0, 100.0),
        ],
    },
    Chain {
        name: "Podcast Limpo",
        tags: "podcast,ruído,limpeza,voz",
        params: &[
            p("denoise", "amount", 60.0, 0.0, 100.0),
            p("dehummer", "harmonics", 5.0, 1.0, 10.0),
            p("dehummer", "q", 30.0, 1.0, 100.0),
            p("dereverb", "amount", 40.0, 0.0, 100.0),
        ],
    },
    Chain {
        name: "Rádio AM",
        tags: "rádio,retro,telefone,vintage",
        params: &[
            p("distortion", "drive", 6.0, 0.0, 48.0),
            p("distortion", "mix", 40.0, 0.0, 100.0),
            p("treble", "boost", 4.0, -24.0, 24.0),
        ],
    },
    Chain {
        name: "Telefone Vintage",
        tags: "telefone,vintage,retro,voz",
        params: &[
            p("distortion", "drive", 14.0, 0.0, 48.0),
            p("distortion", "mix", 70.0, 0.0, 100.0),
            p("treble", "boost", 6.0, -24.0, 24.0),
        ],
    },
    Chain {
        name: "Trailer Épico",
        tags: "trailer,cinema,épico,impacto",
        params: &[
            p("mastering", "widener", 120.0, 0.0, 200.0),
            p("mastering", "reverb", 15.0, 0.0, 100.0),
            p("single_band_compressor", "ratio", 6.0, 1.0, 30.0),
            p("hard_limiter", "boost", 6.0, -30.0, 30.0),
        ],
    },
    Chain {
        name: "Mastering Streaming",
        tags: "mastering,loudness,streaming,master",
        params: &[
            p("mastering", "loudness", 30.0, 0.0, 100.0),
            p("mastering", "exciter", 20.0, 0.0, 100.0),
            p("hard_limiter", "max", -1.0, -30.0, 0.0),
            p("hard_limiter", "boost", 2.0, -30.0, 30.0),
        ],
    },
    Chain {
        name: "Stereo Largo",
        tags: "stereo,largura,espacial,música",
        params: &[
            p("stereo_expander", "expand", 150.0, 0.0, 300.0),
            p("chorus_flanger", "width", 60.0, 0.0, 100.0),
            p("chorus_flanger", "mix", 30.0, 0.0, 100.0),
        ],
    },
    Chain {
        name: "Coro de Igreja",
        tags: "igreja,coro,reverb,catedral",
        params: &[
            p("studio_reverb", "room", 85.0, 0.0, 100.0),
            p("studio_reverb", "decay", 80.0, 0.0, 100.0),
            p("studio_reverb", "wet", 45.0, 0.0, 100.0),
            p("delay", "mix", 30.0, 0.0, 100.0),
            p("delay", "feedback", 25.0, 0.0, 100.0),
        ],
    },
    Chain {
        name: "Vocal Intimista",
        tags: "vocal,sussurro,intimista,voz",
        params: &[
            p("deesser", "reduction", 4.0, 0.0, 24.0),
            p("studio_reverb", "room", 30.0, 0.0, 100.0),
            p("studio_reverb", "wet", 20.0, 0.0, 100.0),
            p("speech_enhance", "mix", 80.0, 0.0, 100.0),
        ],
    },
    Chain {
        name: "Gaming Explosão",
        tags: "gaming,explosão,highlight,games",
        params: &[
            p("distortion", "drive", 18.0, 0.0, 48.0),
            p("distortion", "mix", 60.0, 0.0, 100.0),
            p("bass", "boost", 9.0, -24.0, 24.0),
            p("hard_limiter", "boost", 6.0, -30.0, 30.0),
        ],
    },
    Chain {
        name: "Anime Sino",
        tags: "anime,amv,sino,fantasia",
        params: &[
            p("chorus_flanger", "speed", 2.5, 0.05, 10.0),
            p("chorus_flanger", "intensity", 45.0, 0.0, 100.0),
            p("multitap_delay", "feedback1", 25.0, 0.0, 95.0),
            p("multitap_delay", "mix", 35.0, 0.0, 100.0),
        ],
    },
    Chain {
        name: "Lo-Fi Fita",
        tags: "lo-fi,fita,retro,música",
        params: &[
            p("distortion", "drive", 6.0, 0.0, 48.0),
            p("distortion", "mix", 30.0, 0.0, 100.0),
            p("declicker", "threshold", 40.0, 1.0, 100.0),
            p("declicker", "complexity", 30.0, 1.0, 100.0),
            p("chorus_flanger", "intensity", 20.0, 0.0, 100.0),
        ],
    },
    Chain {
        name: "Robô Vocoder",
        tags: "robô,vocoder,futurista,voz",
        params: &[
            p("flanger", "rate", 4.0, 0.01, 10.0),
            p("flanger", "mix", 60.0, 0.0, 100.0),
            p("flanger", "feedback", 40.0, -100.0, 100.0),
            p("phaser", "depth", 80.0, 0.0, 100.0),
        ],
    },
    Chain {
        name: "Ambiente Floresta",
        tags: "natureza,floresta,ambiente,eco",
        params: &[
            p("analog_delay", "delay", 600.0, 5.0, 8000.0),
            p("analog_delay", "wet", 25.0, 0.0, 100.0),
            p("analog_delay", "feedback", 15.0, 0.0, 200.0),
            p("studio_reverb", "room", 60.0, 0.0, 100.0),
            p("studio_reverb", "wet", 40.0, 0.0, 100.0),
        ],
    },
    Chain {
        name: "Caverna",
        tags: "caverna,reverb,profundo,ambiente",
        params: &[
            p("studio_reverb", "room", 95.0, 0.0, 100.0),
            p("studio_reverb", "decay", 90.0, 0.0, 100.0),
            p("studio_reverb", "damping", 30.0, 0.0, 100.0),
            p("studio_reverb", "wet", 55.0, 0.0, 100.0),
            p("delay", "mix", 25.0, 0.0, 100.0),
            p("delay", "feedback", 20.0, 0.0, 100.0),
        ],
    },
    Chain {
        name: "Impacto Cinema",
        tags: "impacto,cinema,trailer,boom",
        params: &[
            p("hard_limiter", "boost", 8.0, -30.0, 30.0),
            p("bass", "boost", 8.0, -24.0, 24.0),
            p("dynamics", "ratio", 5.0, 1.0, 30.0),
            p("dynamics", "attack", 5.0, 0.1, 500.0),
        ],
    },
    Chain {
        name: "Locução de Rádio",
        tags: "locução,rádio,voz,broadcast",
        params: &[
            p("single_band_compressor", "ratio", 5.0, 1.0, 30.0),
            p("single_band_compressor", "attack", 5.0, 0.1, 300.0),
            p("single_band_compressor", "release", 120.0, 1.0, 3000.0),
            p("treble", "boost", 3.0, -24.0, 24.0),
            p("bass", "boost", 2.0, -24.0, 24.0),
        ],
    },
    Chain {
        name: "Pop Brilhante",
        tags: "pop,música,brilho,master",
        params: &[
            p("treble", "boost", 4.0, -24.0, 24.0),
            p("mastering", "exciter", 25.0, 0.0, 100.0),
            p("stereo_expander", "expand", 120.0, 0.0, 300.0),
        ],
    },
    Chain {
        name: "Gravação Limpa",
        tags: "gravação,ruído,limpeza,estúdio",
        params: &[
            p("denoise", "amount", 70.0, 0.0, 100.0),
            p("declicker", "threshold", 35.0, 1.0, 100.0),
            p("declicker", "complexity", 40.0, 1.0, 100.0),
            p("dehummer", "harmonics", 6.0, 1.0, 10.0),
            p("dehummer", "q", 40.0, 1.0, 100.0),
        ],
    },
    Chain {
        name: "Eco Cinematográfico",
        tags: "eco,cinema,delay,suspense",
        params: &[
            p("multitap_delay", "feedback1", 35.0, 0.0, 95.0),
            p("multitap_delay", "mix", 45.0, 0.0, 100.0),
            p("delay", "feedback", 35.0, 0.0, 100.0),
            p("delay", "mix", 40.0, 0.0, 100.0),
        ],
    },
    Chain {
        name: "Guitarra Saturada",
        tags: "guitarra,rock,distorção,saturação",
        params: &[
            p("distortion", "drive", 24.0, 0.0, 48.0),
            p("distortion", "mix", 80.0, 0.0, 100.0),
            p("phaser", "rate", 1.2, 0.01, 10.0),
            p("phaser", "depth", 60.0, 0.0, 100.0),
        ],
    },
];

/// How many audio presets the table yields (chains × levels).
pub fn count() -> usize {
    CHAINS.len() * LEVELS.len()
}

/// Every audio preset, in table order.
pub fn presets() -> Vec<Preset> {
    CHAINS.iter().flat_map(|c| LEVELS.iter().map(move |l| build(c, *l))).collect()
}

/// One chain at one intensity level. Values are scaled and clamped to the registered range.
pub fn build(chain: &Chain, level: (&'static str, f32)) -> Preset {
    let (level_name, mult) = level;
    let seconds = f32::from(FRAMES) / FPS;
    Preset {
        category: Category::Audio,
        name: format!("Veloce ▸ {} ▸ {} · {}", Category::Audio.label(), chain.name, level_name),
        description: format!("{} · tags: {}", chain.name, chain.tags),
        anchor: Anchor::Scale,
        seconds,
        lanes: chain
            .params
            .iter()
            .map(|q| Lane {
                effect: q.effect,
                param: q.param,
                value: Value::Scalar(vec![(0.0, (q.value * mult).max(q.min).min(q.max))]),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn chain_and_level_counts() {
        assert_eq!(CHAINS.len(), 24);
        assert_eq!(count(), 120);
        assert_eq!(presets().len(), count());
    }

    #[test]
    fn names_are_unique_and_values_are_finite_and_in_range() {
        let all = presets();
        let names: HashSet<&str> = all.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names.len(), all.len(), "duplicate audio preset names");
        for c in CHAINS {
            for q in c.params {
                assert!(q.value.is_finite() && q.min.is_finite() && q.max.is_finite());
                assert!(q.min <= q.max);
            }
        }
        for p in &all {
            for lane in &p.lanes {
                let Value::Scalar(points) = &lane.value else { panic!("audio lanes are scalars") };
                assert_eq!(points.len(), 1);
                let v = points[0].1;
                assert!(v.is_finite(), "{}: {}", p.name, lane.param);
            }
        }
    }
}

