//! The stations, for travellers: their list (searched, filtered by
//! status, ordered, by pages) and each station's page, named by its code.

use network_models::Station;
use zeste::FilterSet;
use zeste::pages::{DetailTemplate, ListTemplate, Listed, PageCall, PageError, PageSet};

/// What the list can be filtered on: `?status=closed`.
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Station)]
pub struct StationFilters {
    #[filter(path = Station::status())]
    pub status: Option<String>,
}

// ANCHOR: set
/// Everyone may read the stations' pages, as the API's list.
#[derive(PageSet)]
#[pages(
    model = Station,
    path = "site/stations",
    name = "stations",
    lookup = code,
    filters = StationFilters,
    list(template = StationList, page_size = 10),
    detail(template = StationPage),
    cached(60),
)]
#[rule(anyone)]
#[search(Station::name(), unaccent)]
#[search(Station::city())]
#[ordering(by(name, city, platforms), default("name"))]
pub struct StationPages;
// ANCHOR_END: set

/// A station as the list shows it.
pub struct Line {
    pub name: String,
    pub city: String,
    pub url: String,
}

/// The list's template.
#[zeste::template("list.html")]
pub struct StationList {
    pub list: Listed<Line>,
}

impl ListTemplate<Station> for StationList {
    async fn new(list: Listed<Station>, page: &PageCall) -> Result<Self, PageError> {
        let list = list.map(|station| Line {
            url: page.url("stations:detail", &[("code", &station.code)]),
            name: station.name,
            city: station.city,
        });
        Ok(StationList { list })
    }
}

/// A station's page.
#[zeste::template("detail.html")]
pub struct StationPage {
    pub station: Station,
    pub list: String,
}

impl DetailTemplate<Station> for StationPage {
    async fn new(station: Station, page: &PageCall) -> Result<Self, PageError> {
        let list = page.url("stations:list", &[]);
        Ok(StationPage { station, list })
    }
}
