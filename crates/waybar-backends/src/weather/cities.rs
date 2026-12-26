use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Local};
use serde::Serialize;
use serde_json::json;

use super::{CitySuggestion, SavedLocation, WeatherConfig, WeatherReport};

const MAX_REQUESTS: usize = 4;

impl SavedLocation {
    pub fn automatic(&self) -> bool {
        self.name.trim().is_empty() && self.latitude.is_none() && self.longitude.is_none()
    }

    fn valid(&self) -> bool {
        match (self.latitude, self.longitude) {
            (Some(lat), Some(lon)) => {
                (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
            }
            (None, None) => !self.name.trim().is_empty(),
            _ => false,
        }
    }

    fn same_place(&self, other: &Self) -> bool {
        match (
            self.latitude,
            self.longitude,
            other.latitude,
            other.longitude,
        ) {
            (Some(a), Some(b), Some(c), Some(d)) => {
                (a - c).abs() < 0.0001 && (b - d).abs() < 0.0001
            }
            _ => self.name.trim().eq_ignore_ascii_case(other.name.trim()),
        }
    }
}

impl From<CitySuggestion> for SavedLocation {
    fn from(city: CitySuggestion) -> Self {
        Self {
            name: city.name,
            region: city.description,
            latitude: Some(city.latitude),
            longitude: Some(city.longitude),
        }
    }
}

#[derive(PartialEq, Eq)]
enum Status {
    Queued,
    Loading(u64),
    Ready,
    Failed,
}

pub struct CityWeather {
    pub location: SavedLocation,
    pub report: WeatherReport,
    pub updated: Option<DateTime<Local>>,
    status: Status,
}

impl CityWeather {
    fn new(location: SavedLocation) -> Self {
        let mut report = WeatherReport::default();
        if !location.name.is_empty() {
            report.place.clone_from(&location.name);
        }
        Self {
            location,
            report,
            updated: None,
            status: Status::Queued,
        }
    }

    pub fn refreshing(&self) -> bool {
        matches!(self.status, Status::Queued | Status::Loading(_))
    }

    pub fn failed(&self) -> bool {
        self.status == Status::Failed
    }
}

pub struct WeatherRequest {
    pub id: u64,
    pub location: SavedLocation,
}

pub struct WeatherBoard {
    cities: Vec<CityWeather>,
    location_path: PathBuf,
    config_path: PathBuf,
    imperial: bool,
    refresh_minutes: u64,
    next_id: u64,
}

fn save(path: &Path, data: &impl Serialize) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(data)?)?;
    fs::rename(tmp, path)
}

impl WeatherBoard {
    pub fn open(location_path: PathBuf, config_path: PathBuf) -> Self {
        let primary: SavedLocation = fs::read(&location_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let config: WeatherConfig = fs::read(&config_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let mut cities = vec![CityWeather::new(primary)];
        for location in config.cities {
            if !location.valid() {
                continue;
            }
            if let Some(existing) = cities.iter_mut().find(|c| c.location.same_place(&location)) {
                if existing.location.region.is_empty() {
                    existing.location.region = location.region;
                }
                continue;
            }
            cities.push(CityWeather::new(location));
        }
        Self {
            cities,
            location_path,
            config_path,
            imperial: config.unit.eq_ignore_ascii_case("imperial"),
            refresh_minutes: config.refresh_minutes,
            next_id: 0,
        }
    }

    pub fn cities(&self) -> &[CityWeather] {
        &self.cities
    }

    pub fn primary(&self) -> &CityWeather {
        &self.cities[0]
    }

    pub fn imperial(&self) -> bool {
        self.imperial
    }

    pub fn refresh_interval(&self) -> Duration {
        Duration::from_secs(self.refresh_minutes.max(1).saturating_mul(60))
    }

    pub fn index_of(&self, location: &SavedLocation) -> Option<usize> {
        self.cities
            .iter()
            .position(|city| city.location.same_place(location))
    }

    fn settings(&self, imperial: bool) -> WeatherConfig {
        WeatherConfig {
            unit: if imperial { "imperial" } else { "metric" }.into(),
            refresh_minutes: self.refresh_minutes,
            cities: self
                .cities
                .iter()
                .filter(|city| !city.location.automatic())
                .map(|city| city.location.clone())
                .collect(),
        }
    }

    pub fn toggle_unit(&mut self) -> io::Result<()> {
        save(&self.config_path, &self.settings(!self.imperial))?;
        self.imperial = !self.imperial;
        Ok(())
    }

    pub fn add(&mut self, location: SavedLocation) -> io::Result<usize> {
        if !location.valid() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "城市坐标无效"));
        }
        if let Some(index) = self.index_of(&location) {
            return Ok(index);
        }
        let mut config = self.settings(self.imperial);
        config.cities.push(location.clone());
        save(&self.config_path, &config)?;
        self.cities.push(CityWeather::new(location));
        Ok(self.cities.len() - 1)
    }

    pub fn remove(&mut self, index: usize) -> io::Result<()> {
        let Some(city) = self.cities.get(index).filter(|_| index != 0) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "请选择其他城市作为默认城市",
            ));
        };
        let mut config = self.settings(self.imperial);
        config.cities.retain(|loc| !loc.same_place(&city.location));
        save(&self.config_path, &config)?;
        self.cities.remove(index);
        Ok(())
    }

    pub fn set_primary(&mut self, index: usize) -> io::Result<()> {
        if index == 0 {
            return Ok(());
        }
        let city = self
            .cities
            .get(index)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "城市不存在"))?;
        let location = &city.location;
        save(&self.config_path, &self.settings(self.imperial))?;
        save(
            &self.location_path,
            &json!({
                "name": location.name,
                "latitude": location.latitude,
                "longitude": location.longitude,
            }),
        )?;
        let selected = self.cities.remove(index);
        if self.primary().location.automatic() {
            self.cities.remove(0);
        }
        self.cities.insert(0, selected);
        Ok(())
    }

    pub fn auto_locate(&mut self) -> io::Result<()> {
        if self.primary().location.automatic() {
            if !self.primary().refreshing() {
                self.cities[0].status = Status::Queued;
            }
            return Ok(());
        }
        save(&self.config_path, &self.settings(self.imperial))?;
        save(&self.location_path, &json!({}))?;
        self.cities
            .insert(0, CityWeather::new(SavedLocation::default()));
        Ok(())
    }

    pub fn refresh_all(&mut self) {
        for city in &mut self.cities {
            if !city.refreshing() {
                city.status = Status::Queued;
            }
        }
    }

    pub fn next_request(&mut self) -> Option<WeatherRequest> {
        let running = self
            .cities
            .iter()
            .filter(|city| matches!(city.status, Status::Loading(_)))
            .count();
        if running >= MAX_REQUESTS {
            return None;
        }
        let city = self
            .cities
            .iter_mut()
            .find(|city| city.status == Status::Queued)?;
        self.next_id += 1;
        city.status = Status::Loading(self.next_id);
        Some(WeatherRequest {
            id: self.next_id,
            location: city.location.clone(),
        })
    }

    pub fn finish(&mut self, id: u64, result: Result<WeatherReport, String>) -> bool {
        let Some(index) = self
            .cities
            .iter()
            .position(|city| city.status == Status::Loading(id))
        else {
            return false;
        };
        let city = &mut self.cities[index];
        match result {
            Ok(report) => {
                city.report = report;
                city.updated = Some(Local::now());
                city.status = Status::Ready;
            }
            Err(error) => {
                eprintln!("天气更新失败 {error}");
                city.status = Status::Failed;
                if city.updated.is_none() {
                    city.report.description = "获取失败".into();
                    if city.location.automatic() {
                        city.report.place = "当前位置".into();
                    }
                }
            }
        }
        index == 0
    }
}
