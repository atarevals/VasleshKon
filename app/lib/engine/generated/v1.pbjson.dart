// This is a generated file - do not edit.
//
// Generated from v1.proto.

// @dart = 3.3

// ignore_for_file: annotate_overrides, camel_case_types, comment_references
// ignore_for_file: constant_identifier_names
// ignore_for_file: curly_braces_in_flow_control_structures
// ignore_for_file: deprecated_member_use_from_same_package, library_prefixes
// ignore_for_file: non_constant_identifier_names, prefer_relative_imports
// ignore_for_file: unused_import

import 'dart:convert' as $convert;
import 'dart:core' as $core;
import 'dart:typed_data' as $typed_data;

@$core.Deprecated('Use choiceDescriptor instead')
const Choice$json = {
  '1': 'Choice',
  '2': [
    {'1': 'CHOICE_UNSPECIFIED', '2': 0},
    {'1': 'CHOICE_CANCEL', '2': 1},
    {'1': 'CHOICE_KEEP', '2': 2},
    {'1': 'CHOICE_STOP', '2': 3},
  ],
};

/// Descriptor for `Choice`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List choiceDescriptor = $convert.base64Decode(
    'CgZDaG9pY2USFgoSQ0hPSUNFX1VOU1BFQ0lGSUVEEAASEQoNQ0hPSUNFX0NBTkNFTBABEg8KC0'
    'NIT0lDRV9LRUVQEAISDwoLQ0hPSUNFX1NUT1AQAw==');

@$core.Deprecated('Use linkDescriptor instead')
const Link$json = {
  '1': 'Link',
  '2': [
    {'1': 'LINK_UNSPECIFIED', '2': 0},
    {'1': 'LINK_REPOSITORY', '2': 1},
    {'1': 'LINK_QUESTION', '2': 2},
    {'1': 'LINK_CONNECTION_ISSUE', '2': 3},
    {'1': 'LINK_LATEST_RELEASE', '2': 4},
  ],
};

/// Descriptor for `Link`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List linkDescriptor = $convert.base64Decode(
    'CgRMaW5rEhQKEExJTktfVU5TUEVDSUZJRUQQABITCg9MSU5LX1JFUE9TSVRPUlkQARIRCg1MSU'
    '5LX1FVRVNUSU9OEAISGQoVTElOS19DT05ORUNUSU9OX0lTU1VFEAMSFwoTTElOS19MQVRFU1Rf'
    'UkVMRUFTRRAE');

@$core.Deprecated('Use reportKindDescriptor instead')
const ReportKind$json = {
  '1': 'ReportKind',
  '2': [
    {'1': 'REPORT_KIND_UNSPECIFIED', '2': 0},
    {'1': 'REPORT_KIND_CONNECTION', '2': 1},
    {'1': 'REPORT_KIND_DISCORD', '2': 2},
    {'1': 'REPORT_KIND_LOG', '2': 3},
    {'1': 'REPORT_KIND_SYSTEM', '2': 4},
    {'1': 'REPORT_KIND_SYSTEM_JSON', '2': 5},
  ],
};

/// Descriptor for `ReportKind`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List reportKindDescriptor = $convert.base64Decode(
    'CgpSZXBvcnRLaW5kEhsKF1JFUE9SVF9LSU5EX1VOU1BFQ0lGSUVEEAASGgoWUkVQT1JUX0tJTk'
    'RfQ09OTkVDVElPThABEhcKE1JFUE9SVF9LSU5EX0RJU0NPUkQQAhITCg9SRVBPUlRfS0lORF9M'
    'T0cQAxIWChJSRVBPUlRfS0lORF9TWVNURU0QBBIbChdSRVBPUlRfS0lORF9TWVNURU1fSlNPTh'
    'AF');

@$core.Deprecated('Use severityDescriptor instead')
const Severity$json = {
  '1': 'Severity',
  '2': [
    {'1': 'SEVERITY_UNSPECIFIED', '2': 0},
    {'1': 'SEVERITY_HEADING', '2': 1},
    {'1': 'SEVERITY_GOOD', '2': 2},
    {'1': 'SEVERITY_INFO', '2': 3},
    {'1': 'SEVERITY_BAD', '2': 4},
  ],
};

/// Descriptor for `Severity`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List severityDescriptor = $convert.base64Decode(
    'CghTZXZlcml0eRIYChRTRVZFUklUWV9VTlNQRUNJRklFRBAAEhQKEFNFVkVSSVRZX0hFQURJTk'
    'cQARIRCg1TRVZFUklUWV9HT09EEAISEQoNU0VWRVJJVFlfSU5GTxADEhAKDFNFVkVSSVRZX0JB'
    'RBAE');

@$core.Deprecated('Use errorCodeDescriptor instead')
const ErrorCode$json = {
  '1': 'ErrorCode',
  '2': [
    {'1': 'ERROR_CODE_UNSPECIFIED', '2': 0},
    {'1': 'ERROR_CODE_MALFORMED_REQUEST', '2': 1},
    {'1': 'ERROR_CODE_INCOMPATIBLE_VERSION', '2': 2},
    {'1': 'ERROR_CODE_UNSUPPORTED', '2': 3},
    {'1': 'ERROR_CODE_STALE_REVISION', '2': 4},
    {'1': 'ERROR_CODE_DUPLICATE_ID', '2': 5},
    {'1': 'ERROR_CODE_INVALID_SELECTION', '2': 6},
    {'1': 'ERROR_CODE_CONFIG_INVALID', '2': 7},
    {'1': 'ERROR_CODE_PERMISSION_DENIED', '2': 8},
    {'1': 'ERROR_CODE_PORT_BUSY', '2': 9},
    {'1': 'ERROR_CODE_OWNER_MISMATCH', '2': 10},
    {'1': 'ERROR_CODE_ROUTE_INCOMPLETE', '2': 11},
    {'1': 'ERROR_CODE_OFFLINE', '2': 12},
    {'1': 'ERROR_CODE_TEST_FAILED', '2': 13},
    {'1': 'ERROR_CODE_SERVICE_UNAVAILABLE', '2': 14},
    {'1': 'ERROR_CODE_INTERNAL', '2': 15},
    {'1': 'ERROR_CODE_CANCELLED', '2': 16},
    {'1': 'ERROR_CODE_WINDOWS_COMPONENT', '2': 17},
    {'1': 'ERROR_CODE_DNS_FAILED', '2': 18},
    {'1': 'ERROR_CODE_FILES_MISSING', '2': 19},
    {'1': 'ERROR_CODE_SETUP_FAILED', '2': 20},
    {'1': 'ERROR_CODE_SETUP_UNFINISHED', '2': 21},
  ],
};

/// Descriptor for `ErrorCode`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List errorCodeDescriptor = $convert.base64Decode(
    'CglFcnJvckNvZGUSGgoWRVJST1JfQ09ERV9VTlNQRUNJRklFRBAAEiAKHEVSUk9SX0NPREVfTU'
    'FMRk9STUVEX1JFUVVFU1QQARIjCh9FUlJPUl9DT0RFX0lOQ09NUEFUSUJMRV9WRVJTSU9OEAIS'
    'GgoWRVJST1JfQ09ERV9VTlNVUFBPUlRFRBADEh0KGUVSUk9SX0NPREVfU1RBTEVfUkVWSVNJT0'
    '4QBBIbChdFUlJPUl9DT0RFX0RVUExJQ0FURV9JRBAFEiAKHEVSUk9SX0NPREVfSU5WQUxJRF9T'
    'RUxFQ1RJT04QBhIdChlFUlJPUl9DT0RFX0NPTkZJR19JTlZBTElEEAcSIAocRVJST1JfQ09ERV'
    '9QRVJNSVNTSU9OX0RFTklFRBAIEhgKFEVSUk9SX0NPREVfUE9SVF9CVVNZEAkSHQoZRVJST1Jf'
    'Q09ERV9PV05FUl9NSVNNQVRDSBAKEh8KG0VSUk9SX0NPREVfUk9VVEVfSU5DT01QTEVURRALEh'
    'YKEkVSUk9SX0NPREVfT0ZGTElORRAMEhoKFkVSUk9SX0NPREVfVEVTVF9GQUlMRUQQDRIiCh5F'
    'UlJPUl9DT0RFX1NFUlZJQ0VfVU5BVkFJTEFCTEUQDhIXChNFUlJPUl9DT0RFX0lOVEVSTkFMEA'
    '8SGAoURVJST1JfQ09ERV9DQU5DRUxMRUQQEBIgChxFUlJPUl9DT0RFX1dJTkRPV1NfQ09NUE9O'
    'RU5UEBESGQoVRVJST1JfQ09ERV9ETlNfRkFJTEVEEBISHAoYRVJST1JfQ09ERV9GSUxFU19NSV'
    'NTSU5HEBMSGwoXRVJST1JfQ09ERV9TRVRVUF9GQUlMRUQQFBIfChtFUlJPUl9DT0RFX1NFVFVQ'
    'X1VORklOSVNIRUQQFQ==');

@$core.Deprecated('Use questionKindDescriptor instead')
const QuestionKind$json = {
  '1': 'QuestionKind',
  '2': [
    {'1': 'QUESTION_KIND_UNSPECIFIED', '2': 0},
    {'1': 'QUESTION_KIND_CONFLICTS', '2': 1},
    {'1': 'QUESTION_KIND_PORT_PROGRAM', '2': 2},
    {'1': 'QUESTION_KIND_PORT_SERVICE', '2': 3},
  ],
};

/// Descriptor for `QuestionKind`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List questionKindDescriptor = $convert.base64Decode(
    'CgxRdWVzdGlvbktpbmQSHQoZUVVFU1RJT05fS0lORF9VTlNQRUNJRklFRBAAEhsKF1FVRVNUSU'
    '9OX0tJTkRfQ09ORkxJQ1RTEAESHgoaUVVFU1RJT05fS0lORF9QT1JUX1BST0dSQU0QAhIeChpR'
    'VUVTVElPTl9LSU5EX1BPUlRfU0VSVklDRRAD');

@$core.Deprecated('Use phaseDescriptor instead')
const Phase$json = {
  '1': 'Phase',
  '2': [
    {'1': 'PHASE_UNSPECIFIED', '2': 0},
    {'1': 'PHASE_UNKNOWN', '2': 1},
    {'1': 'PHASE_NOT_INSTALLED', '2': 2},
    {'1': 'PHASE_REPAIR_NEEDED', '2': 3},
    {'1': 'PHASE_STOPPED', '2': 4},
    {'1': 'PHASE_RUNNING', '2': 5},
    {'1': 'PHASE_STARTING', '2': 6},
    {'1': 'PHASE_STOPPING', '2': 7},
  ],
};

/// Descriptor for `Phase`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List phaseDescriptor = $convert.base64Decode(
    'CgVQaGFzZRIVChFQSEFTRV9VTlNQRUNJRklFRBAAEhEKDVBIQVNFX1VOS05PV04QARIXChNQSE'
    'FTRV9OT1RfSU5TVEFMTEVEEAISFwoTUEhBU0VfUkVQQUlSX05FRURFRBADEhEKDVBIQVNFX1NU'
    'T1BQRUQQBBIRCg1QSEFTRV9SVU5OSU5HEAUSEgoOUEhBU0VfU1RBUlRJTkcQBhISCg5QSEFTRV'
    '9TVE9QUElORxAH');

@$core.Deprecated('Use serviceDescriptor instead')
const Service$json = {
  '1': 'Service',
  '2': [
    {'1': 'SERVICE_UNSPECIFIED', '2': 0},
    {'1': 'SERVICE_DISCORD', '2': 1},
    {'1': 'SERVICE_ROBLOX', '2': 2},
    {'1': 'SERVICE_WATTPAD', '2': 3},
    {'1': 'SERVICE_YOUTUBE', '2': 4},
    {'1': 'SERVICE_KICK', '2': 5},
    {'1': 'SERVICE_TWITCH', '2': 6},
    {'1': 'SERVICE_FIVEM', '2': 7},
  ],
};

/// Descriptor for `Service`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List serviceDescriptor = $convert.base64Decode(
    'CgdTZXJ2aWNlEhcKE1NFUlZJQ0VfVU5TUEVDSUZJRUQQABITCg9TRVJWSUNFX0RJU0NPUkQQAR'
    'ISCg5TRVJWSUNFX1JPQkxPWBACEhMKD1NFUlZJQ0VfV0FUVFBBRBADEhMKD1NFUlZJQ0VfWU9V'
    'VFVCRRAEEhAKDFNFUlZJQ0VfS0lDSxAFEhIKDlNFUlZJQ0VfVFdJVENIEAYSEQoNU0VSVklDRV'
    '9GSVZFTRAH');

@$core.Deprecated('Use startupDescriptor instead')
const Startup$json = {
  '1': 'Startup',
  '2': [
    {'1': 'STARTUP_UNSPECIFIED', '2': 0},
    {'1': 'STARTUP_UNKNOWN', '2': 1},
    {'1': 'STARTUP_ABSENT', '2': 2},
    {'1': 'STARTUP_AUTOMATIC', '2': 3},
    {'1': 'STARTUP_NEEDS_REPAIR', '2': 4},
    {'1': 'STARTUP_MANUAL', '2': 5},
  ],
};

/// Descriptor for `Startup`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List startupDescriptor = $convert.base64Decode(
    'CgdTdGFydHVwEhcKE1NUQVJUVVBfVU5TUEVDSUZJRUQQABITCg9TVEFSVFVQX1VOS05PV04QAR'
    'ISCg5TVEFSVFVQX0FCU0VOVBACEhUKEVNUQVJUVVBfQVVUT01BVElDEAMSGAoUU1RBUlRVUF9O'
    'RUVEU19SRVBBSVIQBBISCg5TVEFSVFVQX01BTlVBTBAF');

@$core.Deprecated('Use bridgeStateDescriptor instead')
const BridgeState$json = {
  '1': 'BridgeState',
  '2': [
    {'1': 'BRIDGE_STATE_UNSPECIFIED', '2': 0},
    {'1': 'BRIDGE_STATE_NOT_APPLICABLE', '2': 1},
    {'1': 'BRIDGE_STATE_ON', '2': 2},
    {'1': 'BRIDGE_STATE_OFF_IN_SETTINGS', '2': 3},
    {'1': 'BRIDGE_STATE_STOPPED', '2': 4},
    {'1': 'BRIDGE_STATE_UNKNOWN', '2': 5},
  ],
};

/// Descriptor for `BridgeState`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List bridgeStateDescriptor = $convert.base64Decode(
    'CgtCcmlkZ2VTdGF0ZRIcChhCUklER0VfU1RBVEVfVU5TUEVDSUZJRUQQABIfChtCUklER0VfU1'
    'RBVEVfTk9UX0FQUExJQ0FCTEUQARITCg9CUklER0VfU1RBVEVfT04QAhIgChxCUklER0VfU1RB'
    'VEVfT0ZGX0lOX1NFVFRJTkdTEAMSGAoUQlJJREdFX1NUQVRFX1NUT1BQRUQQBBIYChRCUklER0'
    'VfU1RBVEVfVU5LTk9XThAF');

@$core.Deprecated('Use setupActionDescriptor instead')
const SetupAction$json = {
  '1': 'SetupAction',
  '2': [
    {'1': 'SETUP_ACTION_UNSPECIFIED', '2': 0},
    {'1': 'SETUP_ACTION_INSTALL', '2': 1},
    {'1': 'SETUP_ACTION_REPAIR', '2': 2},
    {'1': 'SETUP_ACTION_APPLY', '2': 3},
  ],
};

/// Descriptor for `SetupAction`. Decode as a `google.protobuf.EnumDescriptorProto`.
final $typed_data.Uint8List setupActionDescriptor = $convert.base64Decode(
    'CgtTZXR1cEFjdGlvbhIcChhTRVRVUF9BQ1RJT05fVU5TUEVDSUZJRUQQABIYChRTRVRVUF9BQ1'
    'RJT05fSU5TVEFMTBABEhcKE1NFVFVQX0FDVElPTl9SRVBBSVIQAhIWChJTRVRVUF9BQ1RJT05f'
    'QVBQTFkQAw==');

@$core.Deprecated('Use helloDescriptor instead')
const Hello$json = {
  '1': 'Hello',
  '2': [
    {'1': 'abi_version', '3': 1, '4': 1, '5': 13, '10': 'abiVersion'},
    {'1': 'protocol_major', '3': 2, '4': 1, '5': 13, '10': 'protocolMajor'},
    {'1': 'protocol_minor', '3': 3, '4': 1, '5': 13, '10': 'protocolMinor'},
    {'1': 'build', '3': 4, '4': 1, '5': 9, '10': 'build'},
    {'1': 'epoch', '3': 5, '4': 1, '5': 9, '10': 'epoch'},
  ],
};

/// Descriptor for `Hello`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List helloDescriptor = $convert.base64Decode(
    'CgVIZWxsbxIfCgthYmlfdmVyc2lvbhgBIAEoDVIKYWJpVmVyc2lvbhIlCg5wcm90b2NvbF9tYW'
    'pvchgCIAEoDVINcHJvdG9jb2xNYWpvchIlCg5wcm90b2NvbF9taW5vchgDIAEoDVINcHJvdG9j'
    'b2xNaW5vchIUCgVidWlsZBgEIAEoCVIFYnVpbGQSFAoFZXBvY2gYBSABKAlSBWVwb2No');

@$core.Deprecated('Use commandDescriptor instead')
const Command$json = {
  '1': 'Command',
  '2': [
    {'1': 'id', '3': 1, '4': 1, '5': 9, '10': 'id'},
    {
      '1': 'expected_revision',
      '3': 2,
      '4': 1,
      '5': 4,
      '10': 'expectedRevision'
    },
    {
      '1': 'refresh_status',
      '3': 10,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.RefreshStatus',
      '9': 0,
      '10': 'refreshStatus'
    },
    {
      '1': 'start',
      '3': 11,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Start',
      '9': 0,
      '10': 'start'
    },
    {
      '1': 'stop',
      '3': 12,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Stop',
      '9': 0,
      '10': 'stop'
    },
    {
      '1': 'cancel',
      '3': 13,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Cancel',
      '9': 0,
      '10': 'cancel'
    },
    {
      '1': 'get_catalog',
      '3': 14,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.GetCatalog',
      '9': 0,
      '10': 'getCatalog'
    },
    {
      '1': 'evaluate_draft',
      '3': 15,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.EvaluateDraft',
      '9': 0,
      '10': 'evaluateDraft'
    },
    {
      '1': 'apply',
      '3': 16,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Apply',
      '9': 0,
      '10': 'apply'
    },
    {
      '1': 'remove',
      '3': 17,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Remove',
      '9': 0,
      '10': 'remove'
    },
    {
      '1': 'answer',
      '3': 18,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Answer',
      '9': 0,
      '10': 'answer'
    },
    {
      '1': 'diagnose',
      '3': 19,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Diagnose',
      '9': 0,
      '10': 'diagnose'
    },
    {
      '1': 'fix_discord',
      '3': 20,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.FixDiscord',
      '9': 0,
      '10': 'fixDiscord'
    },
    {
      '1': 'set_system_dns',
      '3': 21,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.SetSystemDns',
      '9': 0,
      '10': 'setSystemDns'
    },
    {
      '1': 'read_log',
      '3': 22,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.ReadLog',
      '9': 0,
      '10': 'readLog'
    },
    {
      '1': 'clear_log',
      '3': 23,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.ClearLog',
      '9': 0,
      '10': 'clearLog'
    },
    {
      '1': 'get_report',
      '3': 24,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.GetReport',
      '9': 0,
      '10': 'getReport'
    },
    {
      '1': 'check_update',
      '3': 25,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.CheckUpdate',
      '9': 0,
      '10': 'checkUpdate'
    },
    {
      '1': 'open_link',
      '3': 26,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.OpenLink',
      '9': 0,
      '10': 'openLink'
    },
  ],
  '8': [
    {'1': 'action'},
  ],
};

/// Descriptor for `Command`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List commandDescriptor = $convert.base64Decode(
    'CgdDb21tYW5kEg4KAmlkGAEgASgJUgJpZBIrChFleHBlY3RlZF9yZXZpc2lvbhgCIAEoBFIQZX'
    'hwZWN0ZWRSZXZpc2lvbhI9Cg5yZWZyZXNoX3N0YXR1cxgKIAEoCzIULnZrLnYxLlJlZnJlc2hT'
    'dGF0dXNIAFINcmVmcmVzaFN0YXR1cxIkCgVzdGFydBgLIAEoCzIMLnZrLnYxLlN0YXJ0SABSBX'
    'N0YXJ0EiEKBHN0b3AYDCABKAsyCy52ay52MS5TdG9wSABSBHN0b3ASJwoGY2FuY2VsGA0gASgL'
    'Mg0udmsudjEuQ2FuY2VsSABSBmNhbmNlbBI0CgtnZXRfY2F0YWxvZxgOIAEoCzIRLnZrLnYxLk'
    'dldENhdGFsb2dIAFIKZ2V0Q2F0YWxvZxI9Cg5ldmFsdWF0ZV9kcmFmdBgPIAEoCzIULnZrLnYx'
    'LkV2YWx1YXRlRHJhZnRIAFINZXZhbHVhdGVEcmFmdBIkCgVhcHBseRgQIAEoCzIMLnZrLnYxLk'
    'FwcGx5SABSBWFwcGx5EicKBnJlbW92ZRgRIAEoCzINLnZrLnYxLlJlbW92ZUgAUgZyZW1vdmUS'
    'JwoGYW5zd2VyGBIgASgLMg0udmsudjEuQW5zd2VySABSBmFuc3dlchItCghkaWFnbm9zZRgTIA'
    'EoCzIPLnZrLnYxLkRpYWdub3NlSABSCGRpYWdub3NlEjQKC2ZpeF9kaXNjb3JkGBQgASgLMhEu'
    'dmsudjEuRml4RGlzY29yZEgAUgpmaXhEaXNjb3JkEjsKDnNldF9zeXN0ZW1fZG5zGBUgASgLMh'
    'MudmsudjEuU2V0U3lzdGVtRG5zSABSDHNldFN5c3RlbURucxIrCghyZWFkX2xvZxgWIAEoCzIO'
    'LnZrLnYxLlJlYWRMb2dIAFIHcmVhZExvZxIuCgljbGVhcl9sb2cYFyABKAsyDy52ay52MS5DbG'
    'VhckxvZ0gAUghjbGVhckxvZxIxCgpnZXRfcmVwb3J0GBggASgLMhAudmsudjEuR2V0UmVwb3J0'
    'SABSCWdldFJlcG9ydBI3CgxjaGVja191cGRhdGUYGSABKAsyEi52ay52MS5DaGVja1VwZGF0ZU'
    'gAUgtjaGVja1VwZGF0ZRIuCglvcGVuX2xpbmsYGiABKAsyDy52ay52MS5PcGVuTGlua0gAUghv'
    'cGVuTGlua0IICgZhY3Rpb24=');

@$core.Deprecated('Use refreshStatusDescriptor instead')
const RefreshStatus$json = {
  '1': 'RefreshStatus',
};

/// Descriptor for `RefreshStatus`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List refreshStatusDescriptor =
    $convert.base64Decode('Cg1SZWZyZXNoU3RhdHVz');

@$core.Deprecated('Use startDescriptor instead')
const Start$json = {
  '1': 'Start',
};

/// Descriptor for `Start`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List startDescriptor =
    $convert.base64Decode('CgVTdGFydA==');

@$core.Deprecated('Use stopDescriptor instead')
const Stop$json = {
  '1': 'Stop',
};

/// Descriptor for `Stop`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List stopDescriptor = $convert.base64Decode('CgRTdG9w');

@$core.Deprecated('Use cancelDescriptor instead')
const Cancel$json = {
  '1': 'Cancel',
  '2': [
    {'1': 'operation_id', '3': 1, '4': 1, '5': 9, '10': 'operationId'},
  ],
};

/// Descriptor for `Cancel`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List cancelDescriptor = $convert.base64Decode(
    'CgZDYW5jZWwSIQoMb3BlcmF0aW9uX2lkGAEgASgJUgtvcGVyYXRpb25JZA==');

@$core.Deprecated('Use getCatalogDescriptor instead')
const GetCatalog$json = {
  '1': 'GetCatalog',
};

/// Descriptor for `GetCatalog`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List getCatalogDescriptor =
    $convert.base64Decode('CgpHZXRDYXRhbG9n');

@$core.Deprecated('Use evaluateDraftDescriptor instead')
const EvaluateDraft$json = {
  '1': 'EvaluateDraft',
  '2': [
    {'1': 'draft', '3': 1, '4': 1, '5': 11, '6': '.vk.v1.Draft', '10': 'draft'},
  ],
};

/// Descriptor for `EvaluateDraft`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List evaluateDraftDescriptor = $convert.base64Decode(
    'Cg1FdmFsdWF0ZURyYWZ0EiIKBWRyYWZ0GAEgASgLMgwudmsudjEuRHJhZnRSBWRyYWZ0');

@$core.Deprecated('Use applyDescriptor instead')
const Apply$json = {
  '1': 'Apply',
  '2': [
    {'1': 'draft', '3': 1, '4': 1, '5': 11, '6': '.vk.v1.Draft', '10': 'draft'},
    {'1': 'restart_apps', '3': 2, '4': 1, '5': 8, '10': 'restartApps'},
  ],
};

/// Descriptor for `Apply`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List applyDescriptor = $convert.base64Decode(
    'CgVBcHBseRIiCgVkcmFmdBgBIAEoCzIMLnZrLnYxLkRyYWZ0UgVkcmFmdBIhCgxyZXN0YXJ0X2'
    'FwcHMYAiABKAhSC3Jlc3RhcnRBcHBz');

@$core.Deprecated('Use removeDescriptor instead')
const Remove$json = {
  '1': 'Remove',
};

/// Descriptor for `Remove`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List removeDescriptor =
    $convert.base64Decode('CgZSZW1vdmU=');

@$core.Deprecated('Use answerDescriptor instead')
const Answer$json = {
  '1': 'Answer',
  '2': [
    {'1': 'operation_id', '3': 1, '4': 1, '5': 9, '10': 'operationId'},
    {'1': 'question_id', '3': 2, '4': 1, '5': 9, '10': 'questionId'},
    {
      '1': 'choice',
      '3': 3,
      '4': 1,
      '5': 14,
      '6': '.vk.v1.Choice',
      '10': 'choice'
    },
  ],
};

/// Descriptor for `Answer`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List answerDescriptor = $convert.base64Decode(
    'CgZBbnN3ZXISIQoMb3BlcmF0aW9uX2lkGAEgASgJUgtvcGVyYXRpb25JZBIfCgtxdWVzdGlvbl'
    '9pZBgCIAEoCVIKcXVlc3Rpb25JZBIlCgZjaG9pY2UYAyABKA4yDS52ay52MS5DaG9pY2VSBmNo'
    'b2ljZQ==');

@$core.Deprecated('Use diagnoseDescriptor instead')
const Diagnose$json = {
  '1': 'Diagnose',
  '2': [
    {
      '1': 'services',
      '3': 1,
      '4': 3,
      '5': 14,
      '6': '.vk.v1.Service',
      '10': 'services'
    },
    {'1': 'system', '3': 2, '4': 1, '5': 8, '10': 'system'},
  ],
};

/// Descriptor for `Diagnose`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List diagnoseDescriptor = $convert.base64Decode(
    'CghEaWFnbm9zZRIqCghzZXJ2aWNlcxgBIAMoDjIOLnZrLnYxLlNlcnZpY2VSCHNlcnZpY2VzEh'
    'YKBnN5c3RlbRgCIAEoCFIGc3lzdGVt');

@$core.Deprecated('Use fixDiscordDescriptor instead')
const FixDiscord$json = {
  '1': 'FixDiscord',
};

/// Descriptor for `FixDiscord`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List fixDiscordDescriptor =
    $convert.base64Decode('CgpGaXhEaXNjb3Jk');

@$core.Deprecated('Use setSystemDnsDescriptor instead')
const SetSystemDns$json = {
  '1': 'SetSystemDns',
  '2': [
    {'1': 'cloudflare', '3': 1, '4': 1, '5': 8, '10': 'cloudflare'},
  ],
};

/// Descriptor for `SetSystemDns`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List setSystemDnsDescriptor = $convert.base64Decode(
    'CgxTZXRTeXN0ZW1EbnMSHgoKY2xvdWRmbGFyZRgBIAEoCFIKY2xvdWRmbGFyZQ==');

@$core.Deprecated('Use readLogDescriptor instead')
const ReadLog$json = {
  '1': 'ReadLog',
  '2': [
    {'1': 'issues_only', '3': 1, '4': 1, '5': 8, '10': 'issuesOnly'},
  ],
};

/// Descriptor for `ReadLog`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List readLogDescriptor = $convert
    .base64Decode('CgdSZWFkTG9nEh8KC2lzc3Vlc19vbmx5GAEgASgIUgppc3N1ZXNPbmx5');

@$core.Deprecated('Use clearLogDescriptor instead')
const ClearLog$json = {
  '1': 'ClearLog',
};

/// Descriptor for `ClearLog`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List clearLogDescriptor =
    $convert.base64Decode('CghDbGVhckxvZw==');

@$core.Deprecated('Use getReportDescriptor instead')
const GetReport$json = {
  '1': 'GetReport',
  '2': [
    {
      '1': 'kind',
      '3': 1,
      '4': 1,
      '5': 14,
      '6': '.vk.v1.ReportKind',
      '10': 'kind'
    },
  ],
};

/// Descriptor for `GetReport`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List getReportDescriptor = $convert.base64Decode(
    'CglHZXRSZXBvcnQSJQoEa2luZBgBIAEoDjIRLnZrLnYxLlJlcG9ydEtpbmRSBGtpbmQ=');

@$core.Deprecated('Use checkUpdateDescriptor instead')
const CheckUpdate$json = {
  '1': 'CheckUpdate',
};

/// Descriptor for `CheckUpdate`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List checkUpdateDescriptor =
    $convert.base64Decode('CgtDaGVja1VwZGF0ZQ==');

@$core.Deprecated('Use openLinkDescriptor instead')
const OpenLink$json = {
  '1': 'OpenLink',
  '2': [
    {'1': 'link', '3': 1, '4': 1, '5': 14, '6': '.vk.v1.Link', '10': 'link'},
  ],
};

/// Descriptor for `OpenLink`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List openLinkDescriptor = $convert.base64Decode(
    'CghPcGVuTGluaxIfCgRsaW5rGAEgASgOMgsudmsudjEuTGlua1IEbGluaw==');

@$core.Deprecated('Use draftDescriptor instead')
const Draft$json = {
  '1': 'Draft',
  '2': [
    {
      '1': 'services',
      '3': 1,
      '4': 3,
      '5': 14,
      '6': '.vk.v1.Service',
      '10': 'services'
    },
    {'1': 'mode', '3': 2, '4': 1, '5': 9, '10': 'mode'},
    {'1': 'dns', '3': 3, '4': 1, '5': 9, '10': 'dns'},
    {'1': 'bridge', '3': 4, '4': 1, '5': 8, '10': 'bridge'},
    {'1': 'tray', '3': 5, '4': 1, '5': 8, '10': 'tray'},
    {'1': 'problems_only_log', '3': 6, '4': 1, '5': 8, '10': 'problemsOnlyLog'},
    {'1': 'manual_connect', '3': 7, '4': 1, '5': 8, '10': 'manualConnect'},
  ],
};

/// Descriptor for `Draft`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List draftDescriptor = $convert.base64Decode(
    'CgVEcmFmdBIqCghzZXJ2aWNlcxgBIAMoDjIOLnZrLnYxLlNlcnZpY2VSCHNlcnZpY2VzEhIKBG'
    '1vZGUYAiABKAlSBG1vZGUSEAoDZG5zGAMgASgJUgNkbnMSFgoGYnJpZGdlGAQgASgIUgZicmlk'
    'Z2USEgoEdHJheRgFIAEoCFIEdHJheRIqChFwcm9ibGVtc19vbmx5X2xvZxgGIAEoCFIPcHJvYm'
    'xlbXNPbmx5TG9nEiUKDm1hbnVhbF9jb25uZWN0GAcgASgIUg1tYW51YWxDb25uZWN0');

@$core.Deprecated('Use replyDescriptor instead')
const Reply$json = {
  '1': 'Reply',
  '2': [
    {'1': 'command_id', '3': 1, '4': 1, '5': 9, '10': 'commandId'},
    {
      '1': 'snapshot',
      '3': 10,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Snapshot',
      '9': 0,
      '10': 'snapshot'
    },
    {
      '1': 'accepted',
      '3': 11,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Accepted',
      '9': 0,
      '10': 'accepted'
    },
    {
      '1': 'failure',
      '3': 12,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Failure',
      '9': 0,
      '10': 'failure'
    },
    {
      '1': 'catalog',
      '3': 13,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Catalog',
      '9': 0,
      '10': 'catalog'
    },
    {
      '1': 'draft',
      '3': 14,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.DraftState',
      '9': 0,
      '10': 'draft'
    },
    {
      '1': 'log',
      '3': 15,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.LogView',
      '9': 0,
      '10': 'log'
    },
    {'1': 'report', '3': 16, '4': 1, '5': 9, '9': 0, '10': 'report'},
    {
      '1': 'newer_release',
      '3': 17,
      '4': 1,
      '5': 9,
      '9': 0,
      '10': 'newerRelease'
    },
  ],
  '8': [
    {'1': 'result'},
  ],
};

/// Descriptor for `Reply`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List replyDescriptor = $convert.base64Decode(
    'CgVSZXBseRIdCgpjb21tYW5kX2lkGAEgASgJUgljb21tYW5kSWQSLQoIc25hcHNob3QYCiABKA'
    'syDy52ay52MS5TbmFwc2hvdEgAUghzbmFwc2hvdBItCghhY2NlcHRlZBgLIAEoCzIPLnZrLnYx'
    'LkFjY2VwdGVkSABSCGFjY2VwdGVkEioKB2ZhaWx1cmUYDCABKAsyDi52ay52MS5GYWlsdXJlSA'
    'BSB2ZhaWx1cmUSKgoHY2F0YWxvZxgNIAEoCzIOLnZrLnYxLkNhdGFsb2dIAFIHY2F0YWxvZxIp'
    'CgVkcmFmdBgOIAEoCzIRLnZrLnYxLkRyYWZ0U3RhdGVIAFIFZHJhZnQSIgoDbG9nGA8gASgLMg'
    '4udmsudjEuTG9nVmlld0gAUgNsb2cSGAoGcmVwb3J0GBAgASgJSABSBnJlcG9ydBIlCg1uZXdl'
    'cl9yZWxlYXNlGBEgASgJSABSDG5ld2VyUmVsZWFzZUIICgZyZXN1bHQ=');

@$core.Deprecated('Use catalogDescriptor instead')
const Catalog$json = {
  '1': 'Catalog',
  '2': [
    {
      '1': 'services',
      '3': 1,
      '4': 3,
      '5': 14,
      '6': '.vk.v1.Service',
      '10': 'services'
    },
    {'1': 'modes', '3': 2, '4': 3, '5': 9, '10': 'modes'},
    {'1': 'dns', '3': 3, '4': 3, '5': 9, '10': 'dns'},
    {
      '1': 'defaults',
      '3': 4,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Draft',
      '10': 'defaults'
    },
    {'1': 'version', '3': 5, '4': 1, '5': 9, '10': 'version'},
  ],
};

/// Descriptor for `Catalog`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List catalogDescriptor = $convert.base64Decode(
    'CgdDYXRhbG9nEioKCHNlcnZpY2VzGAEgAygOMg4udmsudjEuU2VydmljZVIIc2VydmljZXMSFA'
    'oFbW9kZXMYAiADKAlSBW1vZGVzEhAKA2RucxgDIAMoCVIDZG5zEigKCGRlZmF1bHRzGAQgASgL'
    'MgwudmsudjEuRHJhZnRSCGRlZmF1bHRzEhgKB3ZlcnNpb24YBSABKAlSB3ZlcnNpb24=');

@$core.Deprecated('Use draftStateDescriptor instead')
const DraftState$json = {
  '1': 'DraftState',
  '2': [
    {
      '1': 'problem',
      '3': 1,
      '4': 1,
      '5': 14,
      '6': '.vk.v1.ErrorCode',
      '10': 'problem'
    },
    {
      '1': 'setup',
      '3': 2,
      '4': 1,
      '5': 14,
      '6': '.vk.v1.SetupAction',
      '10': 'setup'
    },
    {'1': 'changed', '3': 3, '4': 3, '5': 9, '10': 'changed'},
    {'1': 'restarts_discord', '3': 4, '4': 1, '5': 8, '10': 'restartsDiscord'},
  ],
};

/// Descriptor for `DraftState`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List draftStateDescriptor = $convert.base64Decode(
    'CgpEcmFmdFN0YXRlEioKB3Byb2JsZW0YASABKA4yEC52ay52MS5FcnJvckNvZGVSB3Byb2JsZW'
    '0SKAoFc2V0dXAYAiABKA4yEi52ay52MS5TZXR1cEFjdGlvblIFc2V0dXASGAoHY2hhbmdlZBgD'
    'IAMoCVIHY2hhbmdlZBIpChByZXN0YXJ0c19kaXNjb3JkGAQgASgIUg9yZXN0YXJ0c0Rpc2Nvcm'
    'Q=');

@$core.Deprecated('Use logViewDescriptor instead')
const LogView$json = {
  '1': 'LogView',
  '2': [
    {'1': 'rows', '3': 1, '4': 3, '5': 11, '6': '.vk.v1.Line', '10': 'rows'},
    {'1': 'summary', '3': 2, '4': 1, '5': 9, '10': 'summary'},
  ],
};

/// Descriptor for `LogView`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List logViewDescriptor = $convert.base64Decode(
    'CgdMb2dWaWV3Eh8KBHJvd3MYASADKAsyCy52ay52MS5MaW5lUgRyb3dzEhgKB3N1bW1hcnkYAi'
    'ABKAlSB3N1bW1hcnk=');

@$core.Deprecated('Use lineDescriptor instead')
const Line$json = {
  '1': 'Line',
  '2': [
    {
      '1': 'severity',
      '3': 1,
      '4': 1,
      '5': 14,
      '6': '.vk.v1.Severity',
      '10': 'severity'
    },
    {'1': 'time', '3': 2, '4': 1, '5': 9, '10': 'time'},
    {'1': 'text', '3': 3, '4': 1, '5': 9, '10': 'text'},
  ],
};

/// Descriptor for `Line`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List lineDescriptor = $convert.base64Decode(
    'CgRMaW5lEisKCHNldmVyaXR5GAEgASgOMg8udmsudjEuU2V2ZXJpdHlSCHNldmVyaXR5EhIKBH'
    'RpbWUYAiABKAlSBHRpbWUSEgoEdGV4dBgDIAEoCVIEdGV4dA==');

@$core.Deprecated('Use acceptedDescriptor instead')
const Accepted$json = {
  '1': 'Accepted',
  '2': [
    {'1': 'operation_id', '3': 1, '4': 1, '5': 9, '10': 'operationId'},
  ],
};

/// Descriptor for `Accepted`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List acceptedDescriptor = $convert.base64Decode(
    'CghBY2NlcHRlZBIhCgxvcGVyYXRpb25faWQYASABKAlSC29wZXJhdGlvbklk');

@$core.Deprecated('Use failureDescriptor instead')
const Failure$json = {
  '1': 'Failure',
  '2': [
    {
      '1': 'code',
      '3': 1,
      '4': 1,
      '5': 14,
      '6': '.vk.v1.ErrorCode',
      '10': 'code'
    },
    {'1': 'retryable', '3': 2, '4': 1, '5': 8, '10': 'retryable'},
    {'1': 'field', '3': 3, '4': 1, '5': 9, '10': 'field'},
    {'1': 'last_revision', '3': 4, '4': 1, '5': 4, '10': 'lastRevision'},
    {'1': 'detail', '3': 5, '4': 1, '5': 9, '10': 'detail'},
  ],
};

/// Descriptor for `Failure`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List failureDescriptor = $convert.base64Decode(
    'CgdGYWlsdXJlEiQKBGNvZGUYASABKA4yEC52ay52MS5FcnJvckNvZGVSBGNvZGUSHAoJcmV0cn'
    'lhYmxlGAIgASgIUglyZXRyeWFibGUSFAoFZmllbGQYAyABKAlSBWZpZWxkEiMKDWxhc3RfcmV2'
    'aXNpb24YBCABKARSDGxhc3RSZXZpc2lvbhIWCgZkZXRhaWwYBSABKAlSBmRldGFpbA==');

@$core.Deprecated('Use eventDescriptor instead')
const Event$json = {
  '1': 'Event',
  '2': [
    {'1': 'epoch', '3': 1, '4': 1, '5': 9, '10': 'epoch'},
    {'1': 'seq', '3': 2, '4': 1, '5': 4, '10': 'seq'},
    {'1': 'operation_id', '3': 3, '4': 1, '5': 9, '10': 'operationId'},
    {
      '1': 'progress',
      '3': 10,
      '4': 1,
      '5': 14,
      '6': '.vk.v1.Phase',
      '9': 0,
      '10': 'progress'
    },
    {
      '1': 'confirmed',
      '3': 11,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Snapshot',
      '9': 0,
      '10': 'confirmed'
    },
    {
      '1': 'failed',
      '3': 12,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Failure',
      '9': 0,
      '10': 'failed'
    },
    {
      '1': 'line',
      '3': 13,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Line',
      '9': 0,
      '10': 'line'
    },
    {
      '1': 'question',
      '3': 14,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Question',
      '9': 0,
      '10': 'question'
    },
    {
      '1': 'finished',
      '3': 15,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Finished',
      '9': 0,
      '10': 'finished'
    },
  ],
  '8': [
    {'1': 'payload'},
  ],
};

/// Descriptor for `Event`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List eventDescriptor = $convert.base64Decode(
    'CgVFdmVudBIUCgVlcG9jaBgBIAEoCVIFZXBvY2gSEAoDc2VxGAIgASgEUgNzZXESIQoMb3Blcm'
    'F0aW9uX2lkGAMgASgJUgtvcGVyYXRpb25JZBIqCghwcm9ncmVzcxgKIAEoDjIMLnZrLnYxLlBo'
    'YXNlSABSCHByb2dyZXNzEi8KCWNvbmZpcm1lZBgLIAEoCzIPLnZrLnYxLlNuYXBzaG90SABSCW'
    'NvbmZpcm1lZBIoCgZmYWlsZWQYDCABKAsyDi52ay52MS5GYWlsdXJlSABSBmZhaWxlZBIhCgRs'
    'aW5lGA0gASgLMgsudmsudjEuTGluZUgAUgRsaW5lEi0KCHF1ZXN0aW9uGA4gASgLMg8udmsudj'
    'EuUXVlc3Rpb25IAFIIcXVlc3Rpb24SLQoIZmluaXNoZWQYDyABKAsyDy52ay52MS5GaW5pc2hl'
    'ZEgAUghmaW5pc2hlZEIJCgdwYXlsb2Fk');

@$core.Deprecated('Use questionDescriptor instead')
const Question$json = {
  '1': 'Question',
  '2': [
    {'1': 'id', '3': 1, '4': 1, '5': 9, '10': 'id'},
    {
      '1': 'kind',
      '3': 2,
      '4': 1,
      '5': 14,
      '6': '.vk.v1.QuestionKind',
      '10': 'kind'
    },
    {'1': 'names', '3': 3, '4': 3, '5': 9, '10': 'names'},
  ],
};

/// Descriptor for `Question`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List questionDescriptor = $convert.base64Decode(
    'CghRdWVzdGlvbhIOCgJpZBgBIAEoCVICaWQSJwoEa2luZBgCIAEoDjITLnZrLnYxLlF1ZXN0aW'
    '9uS2luZFIEa2luZBIUCgVuYW1lcxgDIAMoCVIFbmFtZXM=');

@$core.Deprecated('Use finishedDescriptor instead')
const Finished$json = {
  '1': 'Finished',
  '2': [
    {'1': 'code', '3': 1, '4': 1, '5': 13, '10': 'code'},
  ],
};

/// Descriptor for `Finished`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List finishedDescriptor =
    $convert.base64Decode('CghGaW5pc2hlZBISCgRjb2RlGAEgASgNUgRjb2Rl');

@$core.Deprecated('Use hostFrameDescriptor instead')
const HostFrame$json = {
  '1': 'HostFrame',
  '2': [
    {
      '1': 'reply',
      '3': 1,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Reply',
      '9': 0,
      '10': 'reply'
    },
    {
      '1': 'event',
      '3': 2,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Event',
      '9': 0,
      '10': 'event'
    },
  ],
  '8': [
    {'1': 'kind'},
  ],
};

/// Descriptor for `HostFrame`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List hostFrameDescriptor = $convert.base64Decode(
    'CglIb3N0RnJhbWUSJAoFcmVwbHkYASABKAsyDC52ay52MS5SZXBseUgAUgVyZXBseRIkCgVldm'
    'VudBgCIAEoCzIMLnZrLnYxLkV2ZW50SABSBWV2ZW50QgYKBGtpbmQ=');

@$core.Deprecated('Use snapshotDescriptor instead')
const Snapshot$json = {
  '1': 'Snapshot',
  '2': [
    {'1': 'epoch', '3': 1, '4': 1, '5': 9, '10': 'epoch'},
    {'1': 'seq', '3': 2, '4': 1, '5': 4, '10': 'seq'},
    {'1': 'revision', '3': 3, '4': 1, '5': 4, '10': 'revision'},
    {'1': 'phase', '3': 4, '4': 1, '5': 14, '6': '.vk.v1.Phase', '10': 'phase'},
    {
      '1': 'services',
      '3': 5,
      '4': 3,
      '5': 14,
      '6': '.vk.v1.Service',
      '10': 'services'
    },
    {
      '1': 'routes',
      '3': 6,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Routes',
      '10': 'routes'
    },
    {
      '1': 'startup',
      '3': 7,
      '4': 1,
      '5': 14,
      '6': '.vk.v1.Startup',
      '10': 'startup'
    },
    {
      '1': 'bridge',
      '3': 8,
      '4': 1,
      '5': 14,
      '6': '.vk.v1.BridgeState',
      '10': 'bridge'
    },
    {
      '1': 'applied',
      '3': 9,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Settings',
      '10': 'applied'
    },
    {
      '1': 'problem',
      '3': 10,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Problem',
      '10': 'problem'
    },
    {
      '1': 'actions',
      '3': 11,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.AvailableActions',
      '10': 'actions'
    },
    {'1': 'active_operation', '3': 12, '4': 1, '5': 9, '10': 'activeOperation'},
    {'1': 'unknown_facts', '3': 13, '4': 3, '5': 9, '10': 'unknownFacts'},
    {'1': 'latest_event', '3': 14, '4': 1, '5': 9, '10': 'latestEvent'},
    {'1': 'setup_unfinished', '3': 15, '4': 1, '5': 8, '10': 'setupUnfinished'},
    {'1': 'portable', '3': 16, '4': 1, '5': 8, '10': 'portable'},
  ],
};

/// Descriptor for `Snapshot`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List snapshotDescriptor = $convert.base64Decode(
    'CghTbmFwc2hvdBIUCgVlcG9jaBgBIAEoCVIFZXBvY2gSEAoDc2VxGAIgASgEUgNzZXESGgoIcm'
    'V2aXNpb24YAyABKARSCHJldmlzaW9uEiIKBXBoYXNlGAQgASgOMgwudmsudjEuUGhhc2VSBXBo'
    'YXNlEioKCHNlcnZpY2VzGAUgAygOMg4udmsudjEuU2VydmljZVIIc2VydmljZXMSJQoGcm91dG'
    'VzGAYgASgLMg0udmsudjEuUm91dGVzUgZyb3V0ZXMSKAoHc3RhcnR1cBgHIAEoDjIOLnZrLnYx'
    'LlN0YXJ0dXBSB3N0YXJ0dXASKgoGYnJpZGdlGAggASgOMhIudmsudjEuQnJpZGdlU3RhdGVSBm'
    'JyaWRnZRIpCgdhcHBsaWVkGAkgASgLMg8udmsudjEuU2V0dGluZ3NSB2FwcGxpZWQSKAoHcHJv'
    'YmxlbRgKIAEoCzIOLnZrLnYxLlByb2JsZW1SB3Byb2JsZW0SMQoHYWN0aW9ucxgLIAEoCzIXLn'
    'ZrLnYxLkF2YWlsYWJsZUFjdGlvbnNSB2FjdGlvbnMSKQoQYWN0aXZlX29wZXJhdGlvbhgMIAEo'
    'CVIPYWN0aXZlT3BlcmF0aW9uEiMKDXVua25vd25fZmFjdHMYDSADKAlSDHVua25vd25GYWN0cx'
    'IhCgxsYXRlc3RfZXZlbnQYDiABKAlSC2xhdGVzdEV2ZW50EikKEHNldHVwX3VuZmluaXNoZWQY'
    'DyABKAhSD3NldHVwVW5maW5pc2hlZBIaCghwb3J0YWJsZRgQIAEoCFIIcG9ydGFibGU=');

@$core.Deprecated('Use routesDescriptor instead')
const Routes$json = {
  '1': 'Routes',
  '2': [
    {'1': 'hosts', '3': 1, '4': 1, '5': 8, '10': 'hosts'},
    {'1': 'dns_rule', '3': 2, '4': 1, '5': 8, '10': 'dnsRule'},
    {
      '1': 'system_dns_cloudflare',
      '3': 3,
      '4': 1,
      '5': 8,
      '10': 'systemDnsCloudflare'
    },
  ],
};

/// Descriptor for `Routes`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List routesDescriptor = $convert.base64Decode(
    'CgZSb3V0ZXMSFAoFaG9zdHMYASABKAhSBWhvc3RzEhkKCGRuc19ydWxlGAIgASgIUgdkbnNSdW'
    'xlEjIKFXN5c3RlbV9kbnNfY2xvdWRmbGFyZRgDIAEoCFITc3lzdGVtRG5zQ2xvdWRmbGFyZQ==');

@$core.Deprecated('Use settingsDescriptor instead')
const Settings$json = {
  '1': 'Settings',
  '2': [
    {'1': 'mode', '3': 1, '4': 1, '5': 9, '10': 'mode'},
    {'1': 'learned_method', '3': 2, '4': 1, '5': 9, '10': 'learnedMethod'},
    {'1': 'dns', '3': 3, '4': 1, '5': 9, '10': 'dns'},
    {'1': 'bridge', '3': 4, '4': 1, '5': 8, '10': 'bridge'},
    {'1': 'tray', '3': 5, '4': 1, '5': 8, '10': 'tray'},
    {'1': 'problems_only_log', '3': 6, '4': 1, '5': 8, '10': 'problemsOnlyLog'},
    {'1': 'manual_connect', '3': 7, '4': 1, '5': 8, '10': 'manualConnect'},
  ],
};

/// Descriptor for `Settings`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List settingsDescriptor = $convert.base64Decode(
    'CghTZXR0aW5ncxISCgRtb2RlGAEgASgJUgRtb2RlEiUKDmxlYXJuZWRfbWV0aG9kGAIgASgJUg'
    '1sZWFybmVkTWV0aG9kEhAKA2RucxgDIAEoCVIDZG5zEhYKBmJyaWRnZRgEIAEoCFIGYnJpZGdl'
    'EhIKBHRyYXkYBSABKAhSBHRyYXkSKgoRcHJvYmxlbXNfb25seV9sb2cYBiABKAhSD3Byb2JsZW'
    '1zT25seUxvZxIlCg5tYW51YWxfY29ubmVjdBgHIAEoCFINbWFudWFsQ29ubmVjdA==');

@$core.Deprecated('Use problemDescriptor instead')
const Problem$json = {
  '1': 'Problem',
  '2': [
    {
      '1': 'conflicts',
      '3': 1,
      '4': 1,
      '5': 11,
      '6': '.vk.v1.Conflicts',
      '9': 0,
      '10': 'conflicts'
    },
    {'1': 'port_owner', '3': 2, '4': 1, '5': 9, '9': 0, '10': 'portOwner'},
  ],
  '8': [
    {'1': 'kind'},
  ],
};

/// Descriptor for `Problem`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List problemDescriptor = $convert.base64Decode(
    'CgdQcm9ibGVtEjAKCWNvbmZsaWN0cxgBIAEoCzIQLnZrLnYxLkNvbmZsaWN0c0gAUgljb25mbG'
    'ljdHMSHwoKcG9ydF9vd25lchgCIAEoCUgAUglwb3J0T3duZXJCBgoEa2luZA==');

@$core.Deprecated('Use conflictsDescriptor instead')
const Conflicts$json = {
  '1': 'Conflicts',
  '2': [
    {'1': 'names', '3': 1, '4': 3, '5': 9, '10': 'names'},
  ],
};

/// Descriptor for `Conflicts`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List conflictsDescriptor =
    $convert.base64Decode('CglDb25mbGljdHMSFAoFbmFtZXMYASADKAlSBW5hbWVz');

@$core.Deprecated('Use availableActionsDescriptor instead')
const AvailableActions$json = {
  '1': 'AvailableActions',
  '2': [
    {
      '1': 'setup',
      '3': 1,
      '4': 1,
      '5': 14,
      '6': '.vk.v1.SetupAction',
      '10': 'setup'
    },
    {'1': 'can_start', '3': 2, '4': 1, '5': 8, '10': 'canStart'},
    {'1': 'can_stop', '3': 3, '4': 1, '5': 8, '10': 'canStop'},
    {'1': 'can_remove', '3': 4, '4': 1, '5': 8, '10': 'canRemove'},
    {'1': 'can_fix_discord', '3': 5, '4': 1, '5': 8, '10': 'canFixDiscord'},
    {'1': 'can_apply', '3': 6, '4': 1, '5': 8, '10': 'canApply'},
  ],
};

/// Descriptor for `AvailableActions`. Decode as a `google.protobuf.DescriptorProto`.
final $typed_data.Uint8List availableActionsDescriptor = $convert.base64Decode(
    'ChBBdmFpbGFibGVBY3Rpb25zEigKBXNldHVwGAEgASgOMhIudmsudjEuU2V0dXBBY3Rpb25SBX'
    'NldHVwEhsKCWNhbl9zdGFydBgCIAEoCFIIY2FuU3RhcnQSGQoIY2FuX3N0b3AYAyABKAhSB2Nh'
    'blN0b3ASHQoKY2FuX3JlbW92ZRgEIAEoCFIJY2FuUmVtb3ZlEiYKD2Nhbl9maXhfZGlzY29yZB'
    'gFIAEoCFINY2FuRml4RGlzY29yZBIbCgljYW5fYXBwbHkYBiABKAhSCGNhbkFwcGx5');
