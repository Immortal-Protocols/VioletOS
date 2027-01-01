# Violet Store review inbox

Keep this pull request open as a draft. It hosts review submissions and should never be merged.

Violet Review Submitter posts a passing review here for one exact release digest. The [workflow on main](https://github.com/Immortal-Protocols/VioletOS/blob/main/.github/workflows/missions-index.yml) independently checks the release and rebuilds it before signing. A comment alone does not grant a badge. The signed Store catalog is the record of publication.

## Building a candidate

Follow the [publisher guide](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/store-releases.md#store-verification). The [trusted builder revision](https://github.com/Immortal-Protocols/VioletOS/tree/0cd699c44a58c5103eedddcee420a3dea326e9f5) at the opening of this inbox is `0cd699c44a58c5103eedddcee420a3dea326e9f5`. Its SDK fingerprint is `d70fef080c37ed86c663ce88ce95757db06ad6dccfd2e8ced1ccc4a6468cee57`. Check the workflow's trusted-builder checkout for any later changes. Use that exact revision for the lock and build steps.

Only post public findings for passing reviews. Keep incomplete, sensitive and failed findings private. See the [Store review policy](https://github.com/Immortal-Protocols/VioletOS/blob/main/store/README.md#optional-automated-review-grants).
