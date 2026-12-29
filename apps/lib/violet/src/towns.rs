// The cities a clock can go by: the name, its land (in the United States: the state), the rule of its time (POSIX, from the time zone database 2026f), and where it lies,
// degrees north and east (when the sun sets there: the night light). A setting keeps a city by its place in this list (`time.city`): a new one goes to the end.
// (Havana is not in it: Cuba keeps its summer time in the winter of 2026, which no such rule says.)
// time.rs beside this has it, and so do the runtime's tz.rs and night.rs (`include!`): what the line at the top says and what an application says is the same time.
pub const TOWNS: [(&str, &str, &str, f32, f32); 212] = {
    const PACIFIC: &str = "PST8PDT,M3.2.0,M11.1.0";
    const MOUNTAIN: &str = "MST7MDT,M3.2.0,M11.1.0";
    const CENTRAL: &str = "CST6CDT,M3.2.0,M11.1.0";
    const EASTERN: &str = "EST5EDT,M3.2.0,M11.1.0";
    const BRITISH: &str = "GMT0BST,M3.5.0/1,M10.5.0";
    const WESTERN: &str = "WET0WEST,M3.5.0/1,M10.5.0";
    const MIDDLE: &str = "CET-1CEST,M3.5.0,M10.5.0/3";
    const EAST: &str = "EET-2EEST,M3.5.0/3,M10.5.0/4";
    const INDIA: &str = "IST-5:30";
    const CHINA: &str = "CST-8";
    const JAPAN: &str = "JST-9";
    const SOUTH_EAST: &str = "AEST-10AEDT,M10.1.0,M4.1.0/3";
    [
        ("San Francisco", "California", PACIFIC, 37.8, -122.4), ("Oakland", "California", PACIFIC, 37.8, -122.3),
        ("Los Angeles", "California", PACIFIC, 34.1, -118.2), ("Seattle", "Washington", PACIFIC, 47.6, -122.3), ("New York", "New York", EASTERN, 40.7, -74.0),
        ("Chicago", "Illinois", CENTRAL, 41.9, -87.6), ("Austin", "Texas", CENTRAL, 30.3, -97.7), ("Miami", "Florida", EASTERN, 25.8, -80.2),
        ("Denver", "Colorado", MOUNTAIN, 39.7, -105.0), ("Boston", "Massachusetts", EASTERN, 42.4, -71.1), ("Honolulu", "Hawaii", "HST10", 21.3, -157.9),
        ("Anchorage", "Alaska", "AKST9AKDT,M3.2.0,M11.1.0", 61.2, -149.9), ("Mexico City", "Mexico", "CST6", 19.4, -99.1),
        ("London", "United Kingdom", BRITISH, 51.5, -0.1), ("Paris", "France", MIDDLE, 48.9, 2.4), ("Berlin", "Germany", MIDDLE, 52.5, 13.4),
        ("Tokyo", "Japan", JAPAN, 35.7, 139.7), ("Sydney", "Australia", SOUTH_EAST, -33.9, 151.2), ("Mumbai", "India", INDIA, 19.1, 72.9),
        ("Cairo", "Egypt", "EET-2EEST,M4.5.5/0,M10.5.4/24", 30.0, 31.2),
        ("San Diego", "California", PACIFIC, 32.7, -117.2), ("San Jose", "California", PACIFIC, 37.3, -121.9), ("Sacramento", "California", PACIFIC, 38.6, -121.5),
        ("Berkeley", "California", PACIFIC, 37.9, -122.3), ("Portland", "Oregon", PACIFIC, 45.5, -122.7), ("Las Vegas", "Nevada", PACIFIC, 36.2, -115.1),
        ("Phoenix", "Arizona", "MST7", 33.4, -112.1), ("Salt Lake City", "Utah", MOUNTAIN, 40.8, -111.9), ("Albuquerque", "New Mexico", MOUNTAIN, 35.1, -106.6),
        ("Boise", "Idaho", MOUNTAIN, 43.6, -116.2), ("Dallas", "Texas", CENTRAL, 32.8, -96.8), ("Houston", "Texas", CENTRAL, 29.8, -95.4),
        ("San Antonio", "Texas", CENTRAL, 29.4, -98.5), ("New Orleans", "Louisiana", CENTRAL, 30.0, -90.1), ("Minneapolis", "Minnesota", CENTRAL, 45.0, -93.3),
        ("Milwaukee", "Wisconsin", CENTRAL, 43.0, -87.9), ("Kansas City", "Missouri", CENTRAL, 39.1, -94.6), ("St. Louis", "Missouri", CENTRAL, 38.6, -90.2),
        ("Nashville", "Tennessee", CENTRAL, 36.2, -86.8), ("Memphis", "Tennessee", CENTRAL, 35.1, -90.0), ("Indianapolis", "Indiana", EASTERN, 39.8, -86.2),
        ("Atlanta", "Georgia", EASTERN, 33.7, -84.4), ("Detroit", "Michigan", EASTERN, 42.3, -83.0), ("Cleveland", "Ohio", EASTERN, 41.5, -81.7),
        ("Columbus", "Ohio", EASTERN, 40.0, -83.0), ("Pittsburgh", "Pennsylvania", EASTERN, 40.4, -80.0), ("Philadelphia", "Pennsylvania", EASTERN, 40.0, -75.2),
        ("Washington", "D.C.", EASTERN, 38.9, -77.0), ("Baltimore", "Maryland", EASTERN, 39.3, -76.6), ("Charlotte", "North Carolina", EASTERN, 35.2, -80.8),
        ("Orlando", "Florida", EASTERN, 28.5, -81.4), ("Tampa", "Florida", EASTERN, 28.0, -82.5), ("Vancouver", "Canada", "PDT7", 49.3, -123.1),
        ("Calgary", "Canada", "CST6", 51.0, -114.1), ("Winnipeg", "Canada", "EST5", 49.9, -97.1), ("Toronto", "Canada", EASTERN, 43.7, -79.4),
        ("Ottawa", "Canada", EASTERN, 45.4, -75.7), ("Montreal", "Canada", EASTERN, 45.5, -73.6), ("Halifax", "Canada", "AST4ADT,M3.2.0,M11.1.0", 44.6, -63.6),
        ("Tijuana", "Mexico", PACIFIC, 32.5, -117.0), ("Guadalajara", "Mexico", "CST6", 20.7, -103.3), ("Monterrey", "Mexico", "CST6", 25.7, -100.3),
        ("San Juan", "Puerto Rico", "AST4", 18.5, -66.1), ("Santo Domingo", "Dominican Republic", "AST4", 18.5, -69.9), ("Kingston", "Jamaica", "EST5", 18.0, -76.8),
        ("Guatemala City", "Guatemala", "CST6", 14.6, -90.5), ("San Jose", "Costa Rica", "CST6", 9.9, -84.1), ("Panama City", "Panama", "EST5", 9.0, -79.5),
        ("Bogota", "Colombia", "COT5", 4.7, -74.1), ("Medellin", "Colombia", "COT5", 6.2, -75.6), ("Caracas", "Venezuela", "VET4", 10.5, -66.9),
        ("Quito", "Ecuador", "ECT5", -0.2, -78.5), ("Lima", "Peru", "PET5", -12.0, -77.0), ("La Paz", "Bolivia", "BOT4", -16.5, -68.1),
        ("Santiago", "Chile", "CLT4CLST,M9.1.6/24,M4.1.6/24", -33.4, -70.7), ("Asuncion", "Paraguay", "PYT3", -25.3, -57.6),
        ("Montevideo", "Uruguay", "UYT3", -34.9, -56.2), ("Buenos Aires", "Argentina", "ART3", -34.6, -58.4), ("Sao Paulo", "Brazil", "BRT3", -23.6, -46.6),
        ("Rio de Janeiro", "Brazil", "BRT3", -22.9, -43.2), ("Brasilia", "Brazil", "BRT3", -15.8, -47.9), ("Recife", "Brazil", "BRT3", -8.1, -34.9),
        ("Reykjavik", "Iceland", "GMT0", 64.1, -21.9), ("Dublin", "Ireland", "GMT0IST,M3.5.0/1,M10.5.0", 53.3, -6.3),
        ("Edinburgh", "United Kingdom", BRITISH, 56.0, -3.2), ("Manchester", "United Kingdom", BRITISH, 53.5, -2.2), ("Lisbon", "Portugal", WESTERN, 38.7, -9.1),
        ("Porto", "Portugal", WESTERN, 41.1, -8.6), ("Madrid", "Spain", MIDDLE, 40.4, -3.7), ("Barcelona", "Spain", MIDDLE, 41.4, 2.2),
        ("Valencia", "Spain", MIDDLE, 39.5, -0.4), ("Lyon", "France", MIDDLE, 45.8, 4.8), ("Marseille", "France", MIDDLE, 43.3, 5.4),
        ("Brussels", "Belgium", MIDDLE, 50.8, 4.4), ("Amsterdam", "Netherlands", MIDDLE, 52.4, 4.9), ("Rotterdam", "Netherlands", MIDDLE, 51.9, 4.5),
        ("Luxembourg", "Europe", MIDDLE, 49.6, 6.1), ("Hamburg", "Germany", MIDDLE, 53.6, 10.0), ("Munich", "Germany", MIDDLE, 48.1, 11.6),
        ("Cologne", "Germany", MIDDLE, 50.9, 7.0), ("Dusseldorf", "Germany", MIDDLE, 51.2, 6.8), ("Frankfurt", "Germany", MIDDLE, 50.1, 8.7),
        ("Stuttgart", "Germany", MIDDLE, 48.8, 9.2), ("Leipzig", "Germany", MIDDLE, 51.3, 12.4), ("Zurich", "Switzerland", MIDDLE, 47.4, 8.5),
        ("Geneva", "Switzerland", MIDDLE, 46.2, 6.1), ("Bern", "Switzerland", MIDDLE, 46.9, 7.4), ("Basel", "Switzerland", MIDDLE, 47.6, 7.6),
        ("Vienna", "Austria", MIDDLE, 48.2, 16.4), ("Milan", "Italy", MIDDLE, 45.5, 9.2), ("Rome", "Italy", MIDDLE, 41.9, 12.5),
        ("Naples", "Italy", MIDDLE, 40.9, 14.3), ("Copenhagen", "Denmark", MIDDLE, 55.7, 12.6), ("Oslo", "Norway", MIDDLE, 59.9, 10.8),
        ("Bergen", "Norway", MIDDLE, 60.4, 5.3), ("Stockholm", "Sweden", MIDDLE, 59.3, 18.1), ("Gothenburg", "Sweden", MIDDLE, 57.7, 12.0),
        ("Helsinki", "Finland", EAST, 60.2, 24.9), ("Tallinn", "Estonia", EAST, 59.4, 24.8), ("Riga", "Latvia", EAST, 56.9, 24.1),
        ("Vilnius", "Lithuania", EAST, 54.7, 25.3), ("Warsaw", "Poland", MIDDLE, 52.2, 21.0), ("Krakow", "Poland", MIDDLE, 50.1, 19.9),
        ("Prague", "Czechia", MIDDLE, 50.1, 14.4), ("Bratislava", "Slovakia", MIDDLE, 48.1, 17.1), ("Budapest", "Hungary", MIDDLE, 47.5, 19.0),
        ("Ljubljana", "Slovenia", MIDDLE, 46.1, 14.5), ("Zagreb", "Croatia", MIDDLE, 45.8, 16.0), ("Belgrade", "Serbia", MIDDLE, 44.8, 20.5),
        ("Sarajevo", "Bosnia and Herzegovina", MIDDLE, 43.9, 18.4), ("Bucharest", "Romania", EAST, 44.4, 26.1), ("Sofia", "Bulgaria", EAST, 42.7, 23.3),
        ("Athens", "Greece", EAST, 38.0, 23.7), ("Kyiv", "Ukraine", EAST, 50.5, 30.5), ("Istanbul", "Turkey", "TRT-3", 41.0, 29.0),
        ("Moscow", "Russia", "MSK-3", 55.8, 37.6), ("Tbilisi", "Georgia", "GET-4", 41.7, 44.8), ("Yerevan", "Armenia", "AMT-4", 40.2, 44.5),
        ("Baku", "Azerbaijan", "AZT-4", 40.4, 49.9), ("Beirut", "Lebanon", "EET-2EEST,M3.5.0/0,M10.5.0/0", 33.9, 35.5), ("Damascus", "Syria", "AST-3", 33.5, 36.3),
        ("Tel Aviv", "Israel", "IST-2IDT,M3.4.4/26,M10.5.0", 32.1, 34.8), ("Ramallah", "Palestine", "EET-2EEST,M3.4.4/50,M10.4.4/50", 31.9, 35.2),
        ("Amman", "Jordan", "AST-3", 31.9, 35.9), ("Baghdad", "Iraq", "AST-3", 33.3, 44.4), ("Kuwait City", "Kuwait", "AST-3", 29.4, 48.0),
        ("Riyadh", "Saudi Arabia", "AST-3", 24.7, 46.7), ("Doha", "Qatar", "AST-3", 25.3, 51.5), ("Dubai", "United Arab Emirates", "GST-4", 25.2, 55.3),
        ("Muscat", "Oman", "GST-4", 23.6, 58.4), ("Tehran", "Iran", "IRST-3:30", 35.7, 51.4), ("Kabul", "Afghanistan", "AFT-4:30", 34.5, 69.2),
        ("Casablanca", "Morocco", "WET0", 33.6, -7.6), ("Algiers", "Algeria", "CET-1", 36.8, 3.1), ("Tunis", "Tunisia", "CET-1", 36.8, 10.2),
        ("Dakar", "Senegal", "GMT0", 14.7, -17.5), ("Accra", "Ghana", "GMT0", 5.6, -0.2), ("Abidjan", "Ivory Coast", "GMT0", 5.3, -4.0),
        ("Lagos", "Nigeria", "WAT-1", 6.5, 3.4), ("Kinshasa", "Congo", "WAT-1", -4.3, 15.3), ("Khartoum", "Sudan", "CAT-2", 15.5, 32.6),
        ("Addis Ababa", "Ethiopia", "EAT-3", 9.0, 38.7), ("Nairobi", "Kenya", "EAT-3", -1.3, 36.8), ("Kampala", "Uganda", "EAT-3", 0.3, 32.6),
        ("Dar es Salaam", "Tanzania", "EAT-3", -6.8, 39.3), ("Johannesburg", "South Africa", "SAST-2", -26.2, 28.0),
        ("Cape Town", "South Africa", "SAST-2", -33.9, 18.4), ("Tashkent", "Uzbekistan", "UZT-5", 41.3, 69.2), ("Almaty", "Kazakhstan", "ALMT-5", 43.2, 76.9),
        ("Karachi", "Pakistan", "PKT-5", 24.9, 67.0), ("Lahore", "Pakistan", "PKT-5", 31.5, 74.4), ("Delhi", "India", INDIA, 28.6, 77.2),
        ("Bengaluru", "India", INDIA, 13.0, 77.6), ("Chennai", "India", INDIA, 13.1, 80.3), ("Kolkata", "India", INDIA, 22.6, 88.4),
        ("Hyderabad", "India", INDIA, 17.4, 78.5), ("Colombo", "Sri Lanka", "SLST-5:30", 6.9, 79.9), ("Kathmandu", "Nepal", "NPT-5:45", 27.7, 85.3),
        ("Dhaka", "Bangladesh", "BST-6", 23.8, 90.4), ("Yangon", "Myanmar", "MMT-6:30", 16.8, 96.2), ("Bangkok", "Thailand", "ICT-7", 13.8, 100.5),
        ("Hanoi", "Vietnam", "ICT-7", 21.0, 105.8), ("Ho Chi Minh City", "Vietnam", "ICT-7", 10.8, 106.6), ("Phnom Penh", "Cambodia", "ICT-7", 11.6, 104.9),
        ("Jakarta", "Indonesia", "WIB-7", -6.2, 106.8), ("Bali", "Indonesia", "WITA-8", -8.7, 115.2), ("Kuala Lumpur", "Malaysia", "SGT-8", 3.1, 101.7),
        ("Singapore", "Asia", "SGT-8", 1.3, 103.8), ("Manila", "Philippines", "PST-8", 14.6, 121.0), ("Hong Kong", "Asia", "HKT-8", 22.3, 114.2),
        ("Taipei", "Taiwan", CHINA, 25.0, 121.6), ("Beijing", "China", CHINA, 39.9, 116.4), ("Shanghai", "China", CHINA, 31.2, 121.5),
        ("Shenzhen", "China", CHINA, 22.5, 114.1), ("Guangzhou", "China", CHINA, 23.1, 113.3), ("Chengdu", "China", CHINA, 30.6, 104.1),
        ("Ulaanbaatar", "Mongolia", "ULAT-8", 47.9, 106.9), ("Seoul", "South Korea", "KST-9", 37.6, 127.0), ("Busan", "South Korea", "KST-9", 35.2, 129.1),
        ("Osaka", "Japan", JAPAN, 34.7, 135.5), ("Kyoto", "Japan", JAPAN, 35.0, 135.8), ("Sapporo", "Japan", JAPAN, 43.1, 141.4),
        ("Perth", "Australia", "AWST-8", -32.0, 115.9), ("Adelaide", "Australia", "ACST-9:30ACDT,M10.1.0,M4.1.0/3", -34.9, 138.6),
        ("Darwin", "Australia", "ACST-9:30", -12.5, 130.8), ("Brisbane", "Australia", "AEST-10", -27.5, 153.0), ("Canberra", "Australia", SOUTH_EAST, -35.3, 149.1),
        ("Melbourne", "Australia", SOUTH_EAST, -37.8, 145.0), ("Hobart", "Australia", SOUTH_EAST, -42.9, 147.3),
        ("Auckland", "New Zealand", "NZST-12NZDT,M9.5.0,M4.1.0/3", -36.8, 174.8), ("Wellington", "New Zealand", "NZST-12NZDT,M9.5.0,M4.1.0/3", -41.3, 174.8),
        ("Suva", "Fiji", "FJT-12", -18.1, 178.4),
    ]
};
