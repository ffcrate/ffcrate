# Phone numbering data

- The checked-in region entries are generated from Google libphonenumber metadata via `google-libphonenumber` 3.2.46. The upstream data carries the Apache-2.0 license. [Source data](https://github.com/google/libphonenumber/blob/master/resources/PhoneNumberMetadata.xml)
- English and Russian region names come from `i18n-iso-countries` 7.14.0 (MIT). [Source data](https://github.com/michaelwittig/node-i18n-iso-countries)

The development script takes the path to a local `node_modules` that provides those datasets. The Rust library includes the resulting static entries, and its build runs offline.
