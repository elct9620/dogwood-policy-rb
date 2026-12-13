# Changelog

## [0.5.0](https://github.com/elct9620/dogwood-policy-rb/compare/v0.4.0...v0.5.0) (2026-12-13)


### Features

* authorize an event built by an EventBuilder ([4f85c92](https://github.com/elct9620/dogwood-policy-rb/commit/4f85c925c075f91a93420f889e9399ffa4651e79))
* build an event with an EventBuilder ([9c4d6e6](https://github.com/elct9620/dogwood-policy-rb/commit/9c4d6e67ada9b1cd9eae6aabecad56cb9fb70dc0))
* give decisions and replay results as hashes ([84dea3e](https://github.com/elct9620/dogwood-policy-rb/commit/84dea3e2b217e0803ff054cece5e794bc47eff56))
* pass dates and addresses as Cedar extension values ([7558b76](https://github.com/elct9620/dogwood-policy-rb/commit/7558b76375b2c634655a35bb4f7fd8d2d09029d1))
* pass Rails durations as Cedar duration values ([39d8e4e](https://github.com/elct9620/dogwood-policy-rb/commit/39d8e4ee884c1cb37bc5d3d4fc90bb2a6ab6fd28))
* read cedar_policy containers by their values ([524e015](https://github.com/elct9620/dogwood-policy-rb/commit/524e015ab39e748177abe4f69d3121aee67065cf))
* take provider declarations as data ([9dea1f3](https://github.com/elct9620/dogwood-policy-rb/commit/9dea1f352504dd2665518fde927635403d2e1aed))

## [0.4.0](https://github.com/elct9620/dogwood-policy-rb/compare/v0.3.0...v0.4.0) (2026-12-11)


### ⚠ BREAKING CHANGES

* take and give event times as Ruby Times

### Features

* check an action schema on its own ([afc3abe](https://github.com/elct9620/dogwood-policy-rb/commit/afc3abe78623c8b4eb40e871a3b4e0e825d78db6))
* take and give event times as Ruby Times ([e4b010e](https://github.com/elct9620/dogwood-policy-rb/commit/e4b010e8e2068bde1afafcfeaf14520b6c80275f))


### Performance Improvements

* build the authorizer and replay from the lowered set ([33eb410](https://github.com/elct9620/dogwood-policy-rb/commit/33eb410d6f8f476745a679af83e32adcc5ad700d))

## [0.3.0](https://github.com/elct9620/dogwood-policy-rb/compare/v0.2.0...v0.3.0) (2026-12-10)


### Features

* explain a parsed policy set in semi-English ([ee97d1f](https://github.com/elct9620/dogwood-policy-rb/commit/ee97d1fa56c5536625f516d62f41d47ab23182a9))
* report provider declaration warnings ([43f3409](https://github.com/elct9620/dogwood-policy-rb/commit/43f34096e68dbb94462d2c469c7c50fbcda9a5a2))


### Performance Improvements

* keep the GVL for calls that take microseconds ([6ef45f5](https://github.com/elct9620/dogwood-policy-rb/commit/6ef45f5fe74cf6d46e44fd71de7cc663d8a82055))

## [0.2.0](https://github.com/elct9620/dogwood-policy-rb/compare/v0.1.0...v0.2.0) (2026-12-10)


### Features

* replay a trace through a lowered policy set ([55b28ec](https://github.com/elct9620/dogwood-policy-rb/commit/55b28ec1df6c30d247427b18f4ea894bdfe2cbec))
* write a lowered policy set as Cedar policies and schema ([3e2bfb9](https://github.com/elct9620/dogwood-policy-rb/commit/3e2bfb9232e812c813d03bd733b4148435ace2c5))

## 0.1.0 (2026-12-10)


### Features

* authorize events with temporal history ([90f4f57](https://github.com/elct9620/dogwood-policy-rb/commit/90f4f57eaa2809b2b25ffb46e93c3486243214ee))
* build and validate policy sets from Dogwood's schema objects ([f3682ad](https://github.com/elct9620/dogwood-policy-rb/commit/f3682ad431ed4c802f89b74e099fa0a7f0274c22))
* release the GVL while Dogwood runs ([b6ab7b9](https://github.com/elct9620/dogwood-policy-rb/commit/b6ab7b9485e893c4cff4a2bee4b97d5f118af0aa))
* take the action of an event as a Cedar entity reference ([23fc3a7](https://github.com/elct9620/dogwood-policy-rb/commit/23fc3a7d59df1f8c48bf7206baee1f36d02d2ffb))
* tell an AuthorizerDecision's verdict as :allow or :deny ([d5490d9](https://github.com/elct9620/dogwood-policy-rb/commit/d5490d9e7a158a920721d11fa2050510b5ab38bc))
