use dialoguer::{theme::ColorfulTheme, Select, Input};
use serde::{Deserialize, Serialize};
use std::{fs::{self, File}, io::{self, Write}, path::{Path, PathBuf}};
use chrono::Local;
use dirs::home_dir;
use walkdir::WalkDir;
use flate2::write::GzEncoder;
use flate2::Compression;
use tar::Builder;
use zip::write::FileOptions;
use colored::*;
use indicatif::ProgressBar;
use std::time::Duration;

#[derive(Serialize, Deserialize, Debug)]
struct Config {
    base_archive_path: String,
    filename_format: String,
    default_format: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct ArchiveRecord {
    filename: String,
    subfolder: String,
    timestamp: String,
    message: String,
}

fn get_config_path() -> PathBuf {
    home_dir().unwrap().join(".archive_tool_config.json")
}

fn get_record_path() -> PathBuf {
    home_dir().unwrap().join(".archive_tool_records.json")
}

fn load_config() -> Config {
    let path = get_config_path();
    if !path.exists() {
        eprintln!("{}", "配置文件不存在，请先运行 init".red());
        std::process::exit(1);
    }
    let content = fs::read_to_string(&path).expect("读取配置文件失败");
    serde_json::from_str(&content).expect("解析配置文件失败")
}

fn save_default_config() {
    let path = get_config_path();
    if path.exists() {
        println!("{} {:?}", "配置文件已存在:".yellow(), path);
        return;
    }
    let cfg = Config {
        base_archive_path: home_dir().unwrap().join("archives").to_str().unwrap().to_string(),
        filename_format: "{name}_{date}".to_string(),
        default_format: "tar.gz".to_string(),
    };
    let json = serde_json::to_string_pretty(&cfg).unwrap();
    fs::write(&path, json).unwrap();
    println!("{} {:?}", "配置文件已创建:".green(), path);
}

fn load_records() -> Vec<ArchiveRecord> {
    let path = get_record_path();
    if !path.exists() {
        return vec![];
    }
    let content = fs::read_to_string(&path).unwrap();
    serde_json::from_str(&content).unwrap_or_default()
}

fn save_record(record: &ArchiveRecord) {
    let mut records = load_records();
    records.push(record.clone());
    let json = serde_json::to_string_pretty(&records).unwrap();
    fs::write(get_record_path(), json).unwrap();
}

fn choose_subfolder(base_path: &Path) -> String {
    println!("{}", "请选择目标子文件夹或输入新文件夹名称:".cyan());
    let mut folders: Vec<String> = fs::read_dir(base_path)
        .unwrap_or_else(|_| panic!("无法读取归档库路径"))
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    folders.push("<新建文件夹>".to_string());

    let selection = Select::with_theme(&ColorfulTheme::default())
        .with_prompt("选择子文件夹")
        .default(0)
        .items(&folders)
        .interact()
        .unwrap();

    if folders[selection] == "<新建文件夹>" {
        let new_folder: String = Input::with_theme(&ColorfulTheme::default())
            .with_prompt("输入新文件夹名称")
            .interact_text()
            .unwrap();
        let new_path = base_path.join(&new_folder);
        fs::create_dir_all(&new_path).unwrap();
        println!("创建新文件夹: {}", new_folder.green());
        new_folder
    } else {
        folders[selection].clone()
    }
}

fn archive_tar(folder_path: &str, archive_path: &Path) -> io::Result<()> {
    let tar_gz = File::create(archive_path)?;
    let enc = GzEncoder::new(tar_gz, Compression::default());
    let mut tar = Builder::new(enc);
    tar.append_dir_all(Path::new(folder_path).file_name().unwrap(), folder_path)?;
    Ok(())
}

fn archive_zip(folder_path: &str, archive_path: &Path) -> io::Result<()> {
    let zip_file = File::create(archive_path)?;
    let mut zip = zip::ZipWriter::new(zip_file);
    let options = FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for entry in WalkDir::new(folder_path) {
        let entry = entry.unwrap();
        let path = entry.path();
        let name = path.strip_prefix(Path::new(folder_path).parent().unwrap()).unwrap();
        if path.is_file() {
            zip.start_file(name.to_string_lossy(), options)?;
            let data = fs::read(path)?;
            zip.write_all(&data)?;
        } else if !name.as_os_str().is_empty() {
            zip.add_directory(name.to_string_lossy(), options)?;
        }
    }
    zip.finish()?;
    Ok(())
}

fn print_tree(path: &Path, prefix: &str) {
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().into_owned();
            println!("{}{}", prefix, file_name.green());
            if entry.path().is_dir() {
                print_tree(&entry.path(), &format!("{}    ", prefix));
            }
        }
    }
}

fn list_archives() {
    let cfg = load_config();
    let base_path = Path::new(&cfg.base_archive_path);
    if !base_path.exists() {
        println!("{}", "归档库不存在".red());
        return;
    }
    println!("{}", "归档库树状结构:".cyan());
    print_tree(base_path, "");
}

fn show_history() {
    let records = load_records();
    if records.is_empty() {
        println!("{}", "没有归档历史".yellow());
        return;
    }
    println!("{}", "归档历史表:".cyan());
    println!("{:<25} {:<30} {:<20} {}", "时间", "文件名", "子文件夹", "信息");
    for r in records {
        println!("{:<25} {:<30} {:<20} {}", r.timestamp, r.filename, r.subfolder, r.message);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        println!("{}", "请输入要归档的文件夹路径".yellow());
        return;
    }
    let folder = &args[1];

    let cfg = load_config();
    fs::create_dir_all(&cfg.base_archive_path).unwrap();

    loop {
        let options = vec!["归档文件", "查看归档库", "查看归档历史", "退出"];
        let selection = Select::with_theme(&ColorfulTheme::default())
            .with_prompt("选择功能")
            .default(0)
            .items(&options)
            .interact()
            .unwrap();

        match selection {
            0 => {
                let target_subfolder = choose_subfolder(Path::new(&cfg.base_archive_path));
                let message: String = Input::with_theme(&ColorfulTheme::default())
                    .with_prompt("填写归档信息")
                    .interact_text()
                    .unwrap();
                let formats = vec!["tar.gz", "zip"];
                let format_selection = Select::with_theme(&ColorfulTheme::default())
                    .with_prompt("选择压缩格式")
                    .default(0)
                    .items(&formats)
                    .interact()
                    .unwrap();
                let archive_format = formats[format_selection];
                let date = Local::now().format("%Y-%m-%d").to_string();
                let name = Path::new(folder).file_name().unwrap().to_string_lossy();
                let filename = format!("{}_{}.{}", name, date, if archive_format=="zip" {"zip"} else {"tar.gz"});
                let archive_path = Path::new(&cfg.base_archive_path).join(&target_subfolder).join(&filename);
                fs::create_dir_all(archive_path.parent().unwrap()).unwrap();

                let pb = ProgressBar::new_spinner();
                pb.set_message("归档中...");
                pb.enable_steady_tick(Duration::from_millis(120));

                if archive_format == "zip" {
                    archive_zip(folder, &archive_path).unwrap();
                } else {
                    archive_tar(folder, &archive_path).unwrap();
                }

                pb.finish_with_message("归档完成");

                let record = ArchiveRecord {
                    filename: filename.clone(),
                    subfolder: target_subfolder.clone(),
                    timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                    message,
                };
                save_record(&record);

                let size = archive_path.metadata().unwrap().len() as f64 / (1024.0*1024.0);
                println!("{} {:?} ({:.2} MB)", "归档完成:".green(), archive_path, size);
            }
            1 => list_archives(),
            2 => show_history(),
            3 => break,
            _ => unreachable!(),
        }
    }
}
