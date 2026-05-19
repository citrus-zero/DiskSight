/// MFT记录的标准大小（1024字节）
const RECORD_SIZE: usize = 1024;

/// 数据运行（Data Run）结构体
///
/// 表示NTFS文件系统中一个连续的数据块区域。
/// 数据运行是NTFS文件分配的基本单位，用于描述文件数据在磁盘上的物理位置。
#[derive(Debug)]
pub struct DataRun {
    /// 该运行包含的簇数量
    ///
    /// 簇是NTFS文件分配的基本单位，一个簇包含多个扇区。
    /// 这个值表示连续分配的簇的数量。
    pub cluster_count: u64,

    /// 该运行的起始逻辑簇号（LCN）
    ///
    /// - `Some(lcn)`: 表示数据实际存储在磁盘上的物理位置
    /// - `None`: 表示稀疏运行（sparse run），数据未实际分配，读取时返回零
    pub lcn: Option<u64>,
}

/// 从MFT记录中提取非驻留$DATA属性的运行列表
pub fn extract_run_list(record: &[u8; RECORD_SIZE]) -> Option<Vec<DataRun>> {
    // 从MFT记录头获取第一个属性的偏移量（偏移20-21字节）
    let mut attr_offset = u16::from_le_bytes([record[20], record[21]]) as usize;

    // 遍历属性列表（最多16个属性，防止无限循环）
    for _attr_idx in 0..16 {
        // 检查属性头是否在记录边界内
        if attr_offset + 8 > RECORD_SIZE {
            break;
        }

        // 读取属性类型（4字节小端序）
        let attr_type =
            u32::from_le_bytes(record[attr_offset..attr_offset + 4].try_into().unwrap());

        // 属性类型0xFFFFFFFF表示属性列表结束
        if attr_type == 0xFFFFFFFF {
            break;
        }

        // 读取属性长度（4字节小端序）
        let attr_len =
            u32::from_le_bytes(record[attr_offset + 4..attr_offset + 8].try_into().unwrap())
                as usize;

        // 属性长度为0表示无效属性
        if attr_len == 0 {
            break;
        }

        // 检查是否为$DATA属性（属性类型0x80）
        if attr_type == 0x80 {
            // 验证属性数据是否在记录边界内
            if attr_offset + 34 > RECORD_SIZE {
                break;
            }

            // 检查是否为非驻留属性（第8字节：0=驻留，1=非驻留）
            if record[attr_offset + 8] != 1 {
                // 如果是驻留属性，跳过继续查找下一个属性
                // 属性偏移量按8字节对齐： (attr_len + 7) & !7
                attr_offset += (attr_len + 7) & !7;
                continue;
            }

            // 读取运行列表在属性内的偏移量（偏移32-33字节）
            let run_offset = u16::from_le_bytes(
                record[attr_offset + 32..attr_offset + 34]
                    .try_into()
                    .unwrap(),
            ) as usize;

            // 计算运行列表在记录中的实际起始位置
            let run_start = attr_offset + run_offset;

            // 验证运行列表起始位置是否有效
            if run_start >= RECORD_SIZE {
                return None;
            }

            // 初始化运行列表解析状态
            let mut runs = Vec::new(); // 存储解析出的数据运行
            let mut offset_in_runlist = 0usize; // 在运行列表内的当前偏移量
            let mut prev_lcn = 0u64; // 前一个运行的LCN（用于相对偏移计算）

            // 遍历运行列表，直到遇到结束标记或超出记录边界
            while run_start + offset_in_runlist < RECORD_SIZE {
                // 读取运行头字节
                let header = record[run_start + offset_in_runlist];

                // 头字节为0表示运行列表结束
                if header == 0 {
                    break;
                }

                // 解析运行头：
                // - 低4位：簇数量字段的字节数
                // - 高4位：LCN偏移字段的字节数
                let len_size = (header & 0x0F) as usize;
                let off_size = (header >> 4) as usize;

                // 计算当前运行的总字节数：头字节 + 簇数量 + LCN偏移
                let step = 1 + len_size + off_size;

                // 检查运行数据是否在记录边界内
                if run_start + offset_in_runlist + step > RECORD_SIZE {
                    break;
                }

                // 提取当前运行的完整字节数据
                let run_bytes =
                    &record[run_start + offset_in_runlist..run_start + offset_in_runlist + step];

                // 分离簇数量字段和LCN偏移字段
                let length_bytes = &run_bytes[1..1 + len_size]; // 簇数量数据
                let offset_bytes = &run_bytes[1 + len_size..]; // LCN偏移数据

                // 解析簇数量：小端序字节序列转换为u64
                let mut cluster_count = 0u64;
                for (i, &b) in length_bytes.iter().enumerate() {
                    cluster_count |= (b as u64) << (8 * i);
                }

                // 解析LCN（逻辑簇号）
                let lcn = if offset_bytes.is_empty() {
                    // 空偏移字段表示稀疏运行（sparse run）
                    None
                } else {
                    // 将偏移字节序列转换为有符号整数（小端序）
                    let mut val = 0i64;
                    for (i, &b) in offset_bytes.iter().enumerate() {
                        val |= (b as i64) << (8 * i);
                    }

                    // 符号扩展处理：如果最高位为1，需要扩展符号位
                    let sign_bit = 1i64 << (offset_bytes.len() * 8 - 1);
                    if val & sign_bit != 0 {
                        val -= 1i64 << (offset_bytes.len() * 8);
                    }

                    // LCN使用相对偏移表示，需要加上前一个运行的LCN
                    Some((prev_lcn as i64 + val) as u64)
                };

                // 更新前一个LCN（稀疏运行保持原值）
                prev_lcn = lcn.unwrap_or(prev_lcn);

                // 将解析出的运行添加到结果列表
                runs.push(DataRun { cluster_count, lcn });

                // 移动到下一个运行
                offset_in_runlist += step;
            }

            // 成功解析运行列表，返回结果
            return Some(runs);
        }

        // 移动到下一个属性：属性偏移量按8字节对齐
        attr_offset += (attr_len + 7) & !7;
    }

    // 未找到有效的非驻留$DATA属性
    None
}
