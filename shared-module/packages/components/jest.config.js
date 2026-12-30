const nextJest = require("next/jest")

const createJestConfig = nextJest()

/** @type {import('jest').Config} */
const customJestConfig = {
  testEnvironment: "jsdom",
  setupFilesAfterEnv: ["<rootDir>/tests/setup-jest.ts"],

  testMatch: ["**/?(*.)+(test|spec).(ts|tsx|js|jsx)"],

  transformIgnorePatterns: ["node_modules/(?!(uuid|until-async|msw|@mswjs/interceptors)/)"],

  testEnvironmentOptions: {
    customExportConditions: ["node"],
  },

  moduleNameMapper: {
    "^@emotion/react/jsx-runtime$": "react/jsx-runtime",
    "^@emotion/react/jsx-dev-runtime$": "react/jsx-dev-runtime",
    "^.+\\.(svg)$": "<rootDir>/__mocks__/svgComponent.tsx",
  },
}

module.exports = createJestConfig(customJestConfig)
