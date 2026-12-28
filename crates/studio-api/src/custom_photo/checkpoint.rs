//! Ограниченная проверка обычного checkpoint SD. Тензоры не десериализуются.
use super::{Error, Result};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Seek};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tensor {
    dtype: String,
    shape: Vec<u64>,
    data_offsets: [u64; 2],
}

impl Tensor {
    fn span(&self) -> Result<(u64, u64)> {
        let bytes: u64 = match self.dtype.as_str() {
            "F64" | "I64" | "U64" => 8,
            "F32" | "I32" | "U32" => 4,
            "F16" | "BF16" | "I16" | "U16" => 2,
            "I8" | "U8" | "BOOL" => 1,
            _ => {
                return Err(Error::Bad(
                    "Неподдерживаемый тип тензора. Выберите стандартный checkpoint SD.",
                ));
            }
        };
        let size = self.shape.iter().try_fold(bytes, |n, d| n.checked_mul(*d));
        let [start, end] = self.data_offsets;
        if size.is_none() || end <= start || Some(end - start) != size {
            return Err(Error::Bad(
                "Размеры и смещения тензора не совпадают. Проверьте файл модели.",
            ));
        }
        Ok((start, end))
    }
}

// Проверка диапазонов и групп весов по черновику локальной Qwen.
pub(super) fn validate_header(header: &Value, payload: u64) -> Result<()> {
    let obj = header
        .as_object()
        .ok_or(Error::Bad("Нужен заголовок SafeTensors."))?;
    let mut spans = Vec::new();
    for (name, spec) in obj {
        if name == "__metadata__" {
            if !spec
                .as_object()
                .is_some_and(|m| m.values().all(Value::is_string))
            {
                return Err(Error::Bad("Некорректные метаданные модели."));
            }
        } else {
            let tensor = Tensor::deserialize(spec)?;
            spans.push(tensor.span()?);
        }
    }
    spans.sort_unstable();
    let mut cursor = 0;
    for (start, end) in spans {
        if start != cursor {
            return Err(Error::Bad("Пропуск или перекрытие данных тензоров."));
        }
        cursor = end;
    }
    if cursor != payload || cursor == 0 {
        return Err(Error::Bad("Размер файла модели не совпадает с заголовком."));
    }
    let shape = |key: &str, expected: &[u64]| {
        obj.get(key).is_some_and(|v| {
            matches!(v["dtype"].as_str(), Some("F16" | "BF16" | "F32"))
                && v["shape"] == serde_json::json!(expected)
        })
    };
    let clip = shape(
        "cond_stage_model.transformer.text_model.final_layer_norm.weight",
        &[768],
    ) || shape("cond_stage_model.model.ln_final.weight", &[1024])
        || (shape(
            "conditioner.embedders.0.transformer.text_model.final_layer_norm.weight",
            &[768],
        ) && shape("conditioner.embedders.1.model.ln_final.weight", &[1280]));
    if !clip
        || !shape(
            "model.diffusion_model.input_blocks.0.0.weight",
            &[320, 4, 3, 3],
        )
        || !shape("model.diffusion_model.out.2.weight", &[4, 320, 3, 3])
        || !shape("first_stage_model.decoder.conv_in.weight", &[512, 4, 3, 3])
        || !shape("first_stage_model.decoder.conv_out.weight", &[3, 128, 3, 3])
    {
        return Err(Error::Bad(
            "Нужен полный checkpoint SD с UNet, VAE и текстовым кодировщиком. Отдельная LoRA не подходит.",
        ));
    }
    Ok(())
}

pub(super) fn inspect(file: &mut File) -> Result<String> {
    let mut len = [0; 8];
    file.read_exact(&mut len)?;
    let len = u64::from_le_bytes(len);
    if !(2..=16 * 1024 * 1024).contains(&len) || file.metadata()?.len() <= 8 + len {
        return Err(Error::Bad(
            "Неверная длина заголовка SafeTensors. Проверьте формат и целостность модели.",
        ));
    }
    let mut data = vec![
        0;
        usize::try_from(len).map_err(|_| Error::Bad("Заголовок слишком велик."))?
    ];
    file.read_exact(&mut data)?;
    if data.first() != Some(&b'{') {
        return Err(Error::Bad("Файл не является моделью SafeTensors."));
    }
    validate_header(
        &serde_json::from_slice(&data)?,
        file.metadata()?
            .len()
            .checked_sub(8 + len)
            .ok_or(Error::Bad("Размер модели изменился."))?,
    )?;
    file.rewind()?;
    let mut digest = Sha256::new();
    std::io::copy(file, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}
