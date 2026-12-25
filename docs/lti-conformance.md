# LTI 1.3 conformance

What this app implements of LTI 1.3 and LTI Advantage in each role, what it does not, and where it differs from the specifications. It is **not** a statement of certification: no 1EdTech certification tests have been run.

Code locations are in [LTI 1.3](./lti.md). The tool role is mounted only when `LTI_ENABLED` is on, and the platform role only when `LTI_TOOLS_ENABLED` is on too.

## Tool role: a platform launches this app

Endpoints are under `/api/v0/lti/tool`.

| Part                                                | State                                                                                                                                                                                                                                                                                                                   |
| --------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| OIDC login initiation                               | Implemented, GET and POST (`/login`)                                                                                                                                                                                                                                                                                    |
| Launch with `form_post`                             | Implemented (`/launch`)                                                                                                                                                                                                                                                                                                 |
| `id_token` validation                               | Implemented, see below                                                                                                                                                                                                                                                                                                  |
| Public key set                                      | Implemented (`/jwks.json`), with the previous key during a rotation                                                                                                                                                                                                                                                     |
| `LtiResourceLinkRequest`                            | Implemented for exam, course, chapter, page and exercise targets                                                                                                                                                                                                                                                        |
| Account linking                                     | Implemented: after a normal login, confirmed by the learner                                                                                                                                                                                                                                                             |
| Dynamic registration                                | Endpoint implemented (`/register`). It asks for the `score` and `lineitem.readonly` scopes, not `lineitem`. A global admin creates the registration link                                                                                                                                                                |
| Deep Linking 2.0                                    | Implemented: the picker returns exams, and published courses, chapters, pages and exercises, as resource links with the `target` custom parameter and a new-window hint. Items whose scores are sent get a line item if they can give points. For a whole course that reports completion or grade its maximum is 1 or 5 |
| Assignment and Grade Services, score                | Implemented for exam, course, chapter, page and exercise targets: points, or for a whole course completion or grade if staff choose it. A score goes only to a line item that the platform says is the link's own. A platform that does not allow the check or does not say whose it is gets no scores                  |
| Assignment and Grade Services, line item management | Implemented in part: line items are read, to check whose they are. None is created, changed or deleted                                                                                                                                                                                                                  |
| Assignment and Grade Services, results              | Not implemented                                                                                                                                                                                                                                                                                                         |
| LTI Client Side postMessages, `lti.frameResize`     | Not implemented                                                                                                                                                                                                                                                                                                         |

Token validation: RS256 only, `kid` required unless the key is pasted in, no `crit` header; issuer, audience and `azp`; `exp` and `iat` with 60 seconds of leeway and a token at most one hour old; a single-use `nonce`; a known deployment; version 1.3.0; and the claims the message type requires. The `state` is bound to the browser with a cookie.

### Differences from the specifications

- A launch into a course that anyone may read opens without an account. It is linked only when the learner logs in and confirms.
- A launch never signs anyone in, creates no account and grants no role. Role claims give no rights; the linked account's own roles decide.
- A connected learner who launches a course, or content in one, keeps access to it without its join code, and is enrolled if it has one course instance that asks nothing at enrolment.
- Accounts are never matched by email. One platform user connects to one account and one account to one platform user per platform.
- A learner cannot remove their link once an exam was opened or taken through it. A link made by opening an exam is therefore permanent from that moment; one made through content selection can be removed until then.
- A launch without `sub` opens only course material that the visitor may read anyway, and nothing is recorded on an account or sent to the platform for it. Anything else is refused.
- What a launch opens comes from the custom parameter `target`, not from `target_link_uri` or the resource link id.
- `client_id` is required in the login request, although the specification makes it optional.
- Nothing is embedded. A login in a frame is not started; the page offers a button that opens a new window.
- Dynamic registration requires every address of the platform to have the same scheme, host and port as its issuer or as an extra origin the admin listed on the draft, and the result stays pending until a global administrator activates it.
- The deep linking return URL must have the scheme, host and port of the platform's issuer or authentication request URL.
- A deep linking request that cannot be answered, because it does not accept `ltiResourceLink` or has no usable `sub`, goes back to the platform with `errormsg` and no items. If the login came from the button in the platform's frame, our own page explains it instead.
- Returned content items have no `url`, so the platform uses the tool's launch address.
- Addresses the platform names at launch are used only on the origins of the registration's issuer, sign-in address and token address (the token address not for return links), and on extra origins that a global admin lists for platforms with several sites.

## Platform role: this app launches a tool

Endpoints are under `/api/v0/lti/platform`. The issuer is the address of this site.

| Part                                      | State                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ----------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Manual tool registration                  | Implemented, global administrators only                                                                                                                                                                                                                                                                                                                                                                                                |
| Dynamic registration of tools             | Not implemented: an administrator adds the tool by hand                                                                                                                                                                                                                                                                                                                                                                                |
| Public key set                            | Implemented (`/jwks.json`), with the previous key during a rotation                                                                                                                                                                                                                                                                                                                                                                    |
| Login initiation                          | Implemented for a global administrator's test launch, the external tool block on course pages, tools in exercises and content selection                                                                                                                                                                                                                                                                                                |
| Authorization endpoint                    | Implemented, GET and POST (`/auth`)                                                                                                                                                                                                                                                                                                                                                                                                    |
| `LtiResourceLinkRequest`                  | Implemented for the test launch, the external tool block and tools in exercises of courses; not for exams                                                                                                                                                                                                                                                                                                                              |
| Custom parameters                         | Implemented, from the tool's registration and the link. See below for the variables                                                                                                                                                                                                                                                                                                                                                    |
| Deep Linking 2.0                          | Implemented (`/deep-link/return`) for the external tool block and tools in exercises, for those who can edit the course. Only `ltiResourceLink` items are accepted: up to 50 at once for the block, one for an exercise. `title`, `text`, `url`, `custom` and the choice between `iframe` and `window` are used; `lineItem` and the rest are ignored, whatever they hold. An existing link can be given other content and keeps its id |
| Submission Review                         | Not implemented                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Token endpoint                            | Implemented (`/token`): `client_credentials` with a signed JWT assertion                                                                                                                                                                                                                                                                                                                                                               |
| Assignment and Grade Services, line items | Implemented (`/ags/...`), read only. Each exercise that uses a tool has one line item, with its name and maximum. Its URL is in the launch if the tool has the scope `lineitem.readonly` or `score`                                                                                                                                                                                                                                    |
| Assignment and Grade Services, scores     | Implemented for tools in exercises. Points are scaled to the exercise's maximum. A score and its comment count only when `gradingProgress` is `FullyGraded`, and one that is not newer than the last such score is ignored. Numbers may also be sent as text. A `timestamp` more than 5 minutes ahead is refused                                                                                                                       |
| Assignment and Grade Services, results    | Not implemented                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Names and Role Provisioning Services      | Not implemented                                                                                                                                                                                                                                                                                                                                                                                                                        |
| LTI Client Side postMessages              | Implemented for tools in a frame: `lti.capabilities`, `lti.put_data` and `lti.get_data`. The login request then has `lti_storage_target=_parent`. The data is gone when the user leaves the page. `lti.frameResize` is not implemented                                                                                                                                                                                                 |
| Messages on return                        | Not implemented: `return_url`, sent only to a tool in a window of its own, is the course page, which ignores `lti_errormsg` and `lti_msg`                                                                                                                                                                                                                                                                                              |

Authorization requests must use `response_type=id_token`, `response_mode=form_post`, `scope=openid`, `prompt=none` or no `prompt`, a registered redirect URI, a `nonce`, and the `login_hint` and `lti_message_hint` of the login request. The user must be signed in here as the one who started the launch.

The context of a launch is the course. Launch roles are `Instructor` for teachers and administrators, `Instructor` and `TeachingAssistant` for assistants, and `Learner` for everyone else, from the user's roles here.

A tool can be allowed the scopes `lineitem.readonly` and `score`.

### Custom parameters

A custom parameter whose whole value is one of these variables is filled in. If a launch has no value for one of them, an empty string is sent, as for the `$Context` ones in an administrator's test launch and the `$ResourceLink` ones in content selection. Any other variable is sent as it is written.

| Variable                                 | Value                                                                                 |
| ---------------------------------------- | ------------------------------------------------------------------------------------- |
| `$User.id`                               | The `sub` of the launch                                                               |
| `$Membership.role`                       | The roles of the launch, separated by commas                                          |
| `$Context.id`                            | The id of the course                                                                  |
| `$Context.id.history`                    | The ids of the courses that the course was copied from, the nearest first             |
| `$ResourceLink.id`                       | The id of the link                                                                    |
| `$Context.title`, `$CourseSection.title` | The name of the course                                                                |
| `$Context.label`, `$CourseSection.label` | The label of the course                                                               |
| `$ResourceLink.id.history`               | The ids of the links that the link was copied from with its course, the nearest first |
| `$ResourceLink.title`                    | The title of the link                                                                 |
| `$ResourceLink.description`              | The description of the link                                                           |

### Names and emails

A launch sends a name (`name`, `given_name`, `family_name`) or an `email` only if both are true:

- An administrator has allowed it in the tool's registration. Both are off by default.
- The user has continued past a notice that said so. The notice is shown before a user's first launch of each tool, and again when the tool is to receive something that the notice did not mention.

An administrator's test launch shows no notice and sends no name or email.

### For tool developers: the token endpoint

Sign a new client assertion for every token request, also when you retry after a 429: each assertion is accepted only once.

- Sign with RS256. The header needs a `kid`, unless the tool is registered with a pasted key.
- `iss` and `sub` are the client id, and `aud` is the address of the token endpoint or the issuer, as one value. `jti`, `iat` and `exp` are required, and `iat` may be at most one hour old.
- An access token lasts one hour. Requested scopes that the tool may not have are left out of it, and the request fails if none remains.

### Differences from the specifications

- The `sub` is a separate identifier for each tool and user, never the user id.
- The `lineitem` scope is never granted: tools cannot create or change line items. A tool that asks for it gets `lineitem.readonly`, if it may have that.
- When the tool's registration and a link have a custom parameter with the same name, the registration's value is sent, also if the link came from deep linking.
- The address of a link must be on one of the origins in the tool's registration, also if the link came from deep linking.
- A score is accepted only for a learner who has opened the exercise's tool and takes the course; for anyone else the answer is 404. A final score for work submitted after the deadline, or one that comes while the exercise is locked or not open to the learner, gets a 403.
- A score above its maximum is accepted and counts as full points.
- Points that a teacher gave are kept. The tool still gets a 204 for its score, and the comment in it is ignored, too.
- A message without `scoreGiven` withdraws the earlier score only when `gradingProgress` is `FullyGraded` or `activityProgress` is `Initialized`.
- After an authorization request that fails, the user sees an error page of this site, and the tool gets no error response.
- `lti.capabilities` and the storage messages are answered only for the origins in the tool's registration. A message from any other origin gets no answer, not even an error.

## References

- [LTI Core 1.3](https://www.imsglobal.org/spec/lti/v1p3/)
- [Security Framework 1.0](https://www.imsglobal.org/spec/security/v1p0/)
- [Deep Linking 2.0](https://www.imsglobal.org/spec/lti-dl/v2p0)
- [Assignment and Grade Services 2.0](https://www.imsglobal.org/spec/lti-ags/v2p0)
- [Names and Role Provisioning Services 2.0](https://www.imsglobal.org/spec/lti-nrps/v2p0)
- [Dynamic Registration](https://www.imsglobal.org/spec/lti-dr/v1p0)
- [Submission Review 1.0](https://www.imsglobal.org/spec/lti-sr/v1p0)
- [LTI Client Side postMessages](https://www.imsglobal.org/spec/lti-cs-pm/v0p1)
- [LTI postMessage Storage](https://www.imsglobal.org/spec/lti-pm-s/v0p1)
- [LTI OIDC Login with LTI Client Side postMessages](https://www.imsglobal.org/spec/lti-cs-oidc/v0p1)
